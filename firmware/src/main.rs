#![no_std]
#![no_main]

use core::mem::MaybeUninit;

use dashboard_core::{Dashboard, DashboardRenderer, model::Update};
use display_interface_spi::SPIInterface;
use embassy_executor::Spawner;
use embassy_futures::join::{join, join5};
use embassy_net::StackResources;
use embassy_time::Timer;
use embedded_hal_bus::spi::ExclusiveDevice;
use energydisplay_firmware::{
    BUILD_ID, MAX_POST_BOOT_RUST_ALLOCATION_SIZE, board, clock, config, display, logging,
    panic_store, seal_allocator,
    tasks::{buttons, mqtt, net, ota, structured_log},
};
use esp_backtrace as _;
#[cfg(feature = "debug")]
use esp_hal::time::Instant;
use esp_hal::{
    gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull},
    ram,
    rng::Rng,
    spi::{
        Mode,
        master::{Config as SpiConfig, Spi},
    },
    time::Rate,
    timer::timg::{MwdtStage, TimerGroup},
};
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config as WifiConfig, ControllerConfig, Interface, WifiController,
    sta::StationConfig,
};
use log::info;
use st7305::{Orientation, St7305};
use static_cell::StaticCell;

esp_bootloader_esp_idf::esp_app_desc!();

// MQTT, SNTP, structured-log HTTP, and OTA can all run alongside DHCP. Keep the
// socket set in stable static storage outside the protected main-stack region.
#[ram(reclaimed)]
static mut NETWORK_RESOURCES: MaybeUninit<StackResources<6>> = MaybeUninit::uninit();
static mut MQTT_BUFFERS: MaybeUninit<mqtt::Buffers> = MaybeUninit::uninit();
static STRUCTURED_LOG_BUFFERS: StaticCell<structured_log::Buffers> = StaticCell::new();
#[ram(reclaimed)]
static mut OTA_BUFFERS: MaybeUninit<ota::Buffers> = MaybeUninit::uninit();

#[esp_hal::main]
async fn main(spawner: Spawner) -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default());
    let previous_panic = panic_store::initialize(peripherals.FLASH);
    logging::initialize();
    match previous_panic {
        Ok(Some(message)) => logging::report_previous_panic(&message),
        Ok(None) => {}
        Err(error) => log::error!("panic storage initialization failed: {:?}", error),
    }
    info!("energydisplay firmware starting; build_id={}", BUILD_ID);
    #[cfg(feature = "debug")]
    info!("DEBUG ENABLED!");

    // Wi-Fi and MbedTLS share the C allocator; rendering uses fixed-capacity storage.
    esp_alloc::heap_allocator!(#[ram(reclaimed)] size: board::RADIO_HEAP_SIZE);
    esp_alloc::heap_allocator!(size: board::TLS_HEAP_SIZE);

    let timer_group = TimerGroup::new(peripherals.TIMG0);
    let mut watchdog = timer_group.wdt;
    watchdog.set_timeout(MwdtStage::Stage0, esp_hal::time::Duration::from_secs(10));
    watchdog.enable();
    info!("watchdog: hardware reset timeout=10s");
    esp_rtos::start(timer_group.timer0, peripherals.FROM_CPU_INTR0);

    let button_config = InputConfig::default().with_pull(Pull::Up);
    let boot_button = Input::new(peripherals.GPIO0, button_config);
    let key_button = Input::new(peripherals.GPIO18, button_config);

    info!(
        "ST7305 native={}x{}, logical={}x{} landscape",
        board::DISPLAY_NATIVE_WIDTH,
        board::DISPLAY_NATIVE_HEIGHT,
        board::DISPLAY_WIDTH,
        board::DISPLAY_HEIGHT,
    );
    info!(
        "SPI mode {} at {}MHz: SCLK=GPIO{}, MOSI=GPIO{}, DC=GPIO{}, CS=GPIO{}, RESET=GPIO{}; TE=GPIO{} unused",
        board::DISPLAY_SPI_MODE,
        board::DISPLAY_SPI_FREQUENCY_MHZ,
        board::DISPLAY_SCLK_GPIO,
        board::DISPLAY_MOSI_GPIO,
        board::DISPLAY_DC_GPIO,
        board::DISPLAY_CS_GPIO,
        board::DISPLAY_RESET_GPIO,
        board::DISPLAY_TE_GPIO,
    );

    let spi_bus = Spi::new(
        peripherals.SPI2,
        SpiConfig::default()
            .with_frequency(Rate::from_mhz(board::DISPLAY_SPI_FREQUENCY_MHZ))
            .with_mode(Mode::_0),
    )
    .unwrap()
    .with_sck(peripherals.GPIO11)
    .with_mosi(peripherals.GPIO12);

    let chip_select = Output::new(peripherals.GPIO40, Level::High, OutputConfig::default());
    let data_command = Output::new(peripherals.GPIO5, Level::Low, OutputConfig::default());
    let reset = Output::new(peripherals.GPIO41, Level::High, OutputConfig::default());

    let spi_device = ExclusiveDevice::new(spi_bus, chip_select, embassy_time::Delay).unwrap();
    let interface = SPIInterface::new(spi_device, data_command);
    let mut panel = St7305::new(interface, reset);

    info!("display: initializing ST7305");
    let mut delay = embassy_time::Delay;
    panel.init_async(&mut delay).await.unwrap();
    panel.set_orientation(Orientation::Landscape);
    info!("display: ST7305 initialized");

    let mut dashboard = Dashboard::default();
    info!("display: initializing dashboard renderer");
    let mut renderer = DashboardRenderer::new();
    info!("display: dashboard renderer initialized");

    info!("display: clearing framebuffer and rendering empty dashboard");
    #[cfg(feature = "debug")]
    let frame_started = Instant::now();
    display::clear_white(&mut panel);
    renderer
        .render(&mut panel, &dashboard.status, clock::now())
        .unwrap();
    #[cfg(feature = "debug")]
    let render_time = frame_started.elapsed();
    #[cfg(feature = "debug")]
    let flush_started = Instant::now();
    panel.flush().unwrap();
    #[cfg(feature = "debug")]
    let flush_time = flush_started.elapsed();
    #[cfg(feature = "debug")]
    info!(
        "display: empty dashboard render_ms={} flush_ms={} total_ms={}",
        render_time.as_millis(),
        flush_time.as_millis(),
        frame_started.elapsed().as_millis()
    );
    let heap_stats = esp_alloc::HEAP.stats();
    info!(
        "heap: {} of {} bytes used after display initialization",
        heap_stats.current_usage, heap_stats.size
    );

    let station_config = WifiConfig::Station(
        StationConfig::default()
            .with_ssid(
                config::WIFI_SSID
                    .try_into()
                    .expect("WIFI_SSID exceeds the Wi-Fi driver limit"),
            )
            .with_authentication(AuthenticationMethodConfig::Wpa2Personal(
                config::WIFI_PASSWORD
                    .try_into()
                    .expect("WIFI_PASSWORD exceeds the Wi-Fi driver limit"),
            )),
    );

    info!("wifi: initializing station");
    let wifi_interface = Interface::station();
    let controller = WifiController::new(
        peripherals.WIFI,
        ControllerConfig::default()
            // The ESP32-S3 vendor driver always uses dynamic RX/TX packet copies.
            // Keep those unavoidable allocations strictly bounded and disable AMPDU's
            // additional reorder state; application traffic does not need aggregation.
            .with_static_rx_buf_num(4)
            .with_dynamic_rx_buf_num(8)
            .with_static_tx_buf_num(0)
            .with_dynamic_tx_buf_num(8)
            .with_ampdu_rx_enable(false)
            .with_ampdu_tx_enable(false)
            .with_rx_ba_win(0)
            .with_initial_config(station_config),
    )
    .expect("failed to initialize Wi-Fi controller");

    let rng = Rng::new();
    let seed = (rng.random() as u64) << 32 | rng.random() as u64;
    // SAFETY: `main` initializes this uninitialized static exactly once and
    // Embassy owns the returned reference for the rest of the program.
    let network_resources = unsafe {
        let storage = core::ptr::addr_of_mut!(NETWORK_RESOURCES);
        (*storage).write(StackResources::new())
    };
    // SAFETY: `main` initializes this uninitialized static exactly once and
    // the MQTT task owns it for the rest of the program.
    let mqtt_buffers = unsafe {
        let storage = core::ptr::addr_of_mut!(MQTT_BUFFERS);
        (*storage).write(mqtt::Buffers::new())
    };
    let structured_log_buffers = STRUCTURED_LOG_BUFFERS.init(structured_log::Buffers::new());
    structured_log_buffers.initialize();
    // SAFETY: `main` initializes this uninitialized static exactly once and
    // the OTA task owns the returned reference for the rest of the program.
    let ota_buffers = unsafe {
        let storage = core::ptr::addr_of_mut!(OTA_BUFFERS);
        (*storage).write(ota::Buffers::new())
    };
    let (stack, runner) = embassy_net::new(
        wifi_interface,
        embassy_net::Config::dhcpv4(Default::default()),
        network_resources,
        seed,
    );
    let heap_stats = esp_alloc::HEAP.stats();
    info!(
        "heap: {} of {} bytes used after display and network initialization",
        heap_stats.current_usage, heap_stats.size
    );

    ota::confirm_running_image();
    seal_allocator();
    info!(
        "memory: boot complete; Rust allocations limited to {} bytes each",
        MAX_POST_BOOT_RUST_ALLOCATION_SIZE
    );

    spawner.spawn(buttons::task(boot_button, key_button).unwrap());
    spawner.spawn(structured_log::task(stack, structured_log_buffers).unwrap());
    spawner.spawn(ota::task(stack, ota_buffers).unwrap());

    // Borrow the large panel/dashboard state instead of moving it into a second
    // future, which creates large temporaries in the main task's poll frame.
    let display_task = async {
        loop {
            let update = mqtt::UPDATES.receive().await;
            let now = clock::now();
            let mut non_summary_update = !matches!(update, Update::DailySummary(_));
            let mut summary_received = match update {
                Update::DailySummary(summary) => now.is_none_or(|now| summary.is_for(now)),
                _ => false,
            };
            dashboard.apply(update, now);
            while let Ok(update) = mqtt::UPDATES.try_receive() {
                non_summary_update |= !matches!(update, Update::DailySummary(_));
                if let Update::DailySummary(summary) = update {
                    summary_received |= now.is_none_or(|now| summary.is_for(now));
                }
                dashboard.apply(update, now);
            }

            if let Some(timestamp) = clock::utc_now()
                && (non_summary_update || summary_received)
            {
                mqtt::queue_summary_update(mqtt::SummaryUpdate {
                    snapshot: mqtt::SummarySnapshot {
                        timestamp,
                        grid_import: dashboard.status.grid_import_hourly,
                        grid_export: dashboard.status.grid_export_hourly,
                        solar_production: dashboard.status.solar_production_hourly,
                    },
                    summary_received_at: summary_received.then_some(timestamp),
                });
            }

            #[cfg(feature = "debug")]
            let frame_started = Instant::now();
            display::clear_white(&mut panel);
            renderer.render(&mut panel, &dashboard.status, now).unwrap();
            #[cfg(feature = "debug")]
            let render_time = frame_started.elapsed();
            #[cfg(feature = "debug")]
            let flush_started = Instant::now();
            panel.flush().unwrap();
            #[cfg(feature = "debug")]
            let flush_time = flush_started.elapsed();
            #[cfg(feature = "debug")]
            info!(
                "display: dashboard render_ms={} flush_ms={} total_ms={}",
                render_time.as_millis(),
                flush_time.as_millis(),
                frame_started.elapsed().as_millis()
            );
        }
    };

    let watchdog_task = async move {
        loop {
            watchdog.feed();
            Timer::after_secs(1).await;
        }
    };

    join5(
        net::runner_task(runner),
        net::connection_task(controller),
        join(net::status_task(stack), clock::run(stack)),
        mqtt::run(stack, mqtt_buffers),
        join(display_task, watchdog_task),
    )
    .await;

    panic!("a long-lived firmware task exited unexpectedly")
}
