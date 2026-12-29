use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct TemperatureData {
    pub temperature: f64,
    pub humidity: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct HeatpumpData {
    #[serde(rename = "Indoor ambient temp. (R1T)")]
    pub indoor_temperature: f64,
    #[serde(rename = "R1T-Outdoor air temp.")]
    pub outdoor_temperature: f64,
    #[serde(rename = "DHW tank temp. (R5T)")]
    pub dhw_temperature: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct PowerData {
    pub power: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct SolarData {
    #[serde(rename = "PV1InputPower")]
    pub pv1_input_power: f64,
    #[serde(rename = "PV2InputPower")]
    pub pv2_input_power: f64,
    #[serde(rename = "PVEnergyToday")]
    pub energy_today: f64,
    #[serde(rename = "BDCChargePower")]
    pub battery_charge_power: f64,
    #[serde(rename = "BDCDischargePower")]
    pub battery_discharge_power: f64,
    #[serde(rename = "BDCStateOfCharge")]
    pub battery_state_of_charge: f64,
    #[serde(rename = "DischargeEnergyToday")]
    pub battery_discharge_energy_today: f64,
    #[serde(rename = "ChargeEnergyToday")]
    pub battery_charge_energy_today: f64,
}

impl SolarData {
    pub fn pv_total_power(self) -> f64 {
        self.pv1_input_power + self.pv2_input_power
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct GarageSolarData {
    #[serde(rename = "PVTotalPower")]
    pub pv_total_power: f64,
    #[serde(rename = "PVEnergyToday")]
    pub energy_today: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct GridData {
    pub power_import: f64,
    pub power_export: f64,
    pub power_import_today: f64,
    pub power_export_today: f64,
    pub quarterly_peak_current: f64,
    pub quarterly_peak_month: f64,
    pub quarterly_peak_year: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
}

impl LocalDateTime {
    pub const fn new(year: i32, month: u8, day: u8, weekday: u8, hour: u8, minute: u8) -> Self {
        Self {
            year,
            month,
            day,
            weekday,
            hour,
            minute,
        }
    }

    const fn same_date(self, other: Self) -> bool {
        self.year == other.year && self.month == other.month && self.day == other.day
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HourlyData {
    pub values_at_hour_start: [f64; 24],
    pub values: [f64; 24],
    #[serde(skip)]
    last_update: Option<LocalDateTime>,
    #[serde(skip)]
    baseline_present: [bool; 24],
    #[serde(skip)]
    last_value: Option<f64>,
}

impl Default for HourlyData {
    fn default() -> Self {
        Self {
            values_at_hour_start: [0.0; 24],
            values: [0.0; 24],
            last_update: None,
            baseline_present: [false; 24],
            last_value: None,
        }
    }
}

impl HourlyData {
    pub fn append_value(&mut self, cumulative_kwh: f64, now: LocalDateTime) {
        let hour = usize::from(now.hour.min(23));
        let date_changed = self
            .last_update
            .is_some_and(|previous| !previous.same_date(now));

        if date_changed {
            self.values_at_hour_start = [0.0; 24];
            self.values = [0.0; 24];
            self.baseline_present = [false; 24];
            self.last_value = None;
        }

        let hour_changed = self
            .last_update
            .is_some_and(|previous| previous.hour != now.hour);
        if date_changed || hour_changed || !self.baseline_present[hour] {
            self.set_baseline(hour, cumulative_kwh);
        } else {
            let baseline = self.values_at_hour_start[hour];
            if self
                .last_value
                .is_some_and(|previous| cumulative_kwh < previous)
            {
                self.set_baseline(hour, cumulative_kwh);
            } else {
                self.values[hour] = (cumulative_kwh - baseline) * 1000.0;
            }
        }

        self.last_update = Some(now);
        self.last_value = Some(cumulative_kwh);
    }

    pub fn mark_restored(&mut self, now: LocalDateTime) {
        self.last_update = Some(now);
        self.last_value = None;
        self.mark_baselines_present();
    }

    pub fn mark_restored_without_time(&mut self) {
        self.last_update = None;
        self.last_value = None;
        self.mark_baselines_present();
    }

    fn mark_baselines_present(&mut self) {
        for hour in 0..24 {
            self.baseline_present[hour] = self.values_at_hour_start[hour] != 0.0;
        }
    }

    fn set_baseline(&mut self, hour: usize, cumulative_kwh: f64) {
        self.values_at_hour_start[hour] = cumulative_kwh;
        self.values[hour] = 0.0;
        self.baseline_present[hour] = true;
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnergyStatus {
    pub grid: GridData,
    pub solar_current: f64,
    pub solar_current_home: f64,
    pub solar_current_garage: f64,
    pub solar_today: f64,
    pub battery_percentage: f64,
    pub battery_charge_current: f64,
    pub battery_discharge_current: f64,
    pub battery_discharge_energy_today: f64,
    pub battery_charge_energy_today: f64,
    pub heatpump_recommend: bool,
    pub heatpump_force: bool,
    pub heatpump_data: HeatpumpData,
    pub heatpump_power: i32,
    pub heatpump_power_buh: i32,
    pub heatpump_cop: f64,
    pub outdoor_sensor: TemperatureData,
    pub solar_production_hourly: HourlyData,
    pub grid_import_hourly: HourlyData,
    pub grid_export_hourly: HourlyData,
}

pub type SummaryDate = jiff::civil::Date;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DailySummary {
    pub date: SummaryDate,
    pub solar_production: HourlyData,
    pub grid_import: HourlyData,
    pub grid_export: HourlyData,
}

impl DailySummary {
    pub fn is_for(self, now: LocalDateTime) -> bool {
        i32::from(self.date.year()) == now.year
            && self.date.month() as u8 == now.month
            && self.date.day() as u8 == now.day
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Update {
    Heatpump(HeatpumpData),
    HeatpumpPower(i32),
    HeatpumpBackupPower(i32),
    HeatpumpCop(f64),
    HeatpumpRecommend(bool),
    HeatpumpForce(bool),
    OutdoorSensor(TemperatureData),
    Solar(SolarData),
    GarageSolar(GarageSolarData),
    Grid(GridData),
    DailySummary(DailySummary),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dashboard {
    pub status: EnergyStatus,
    solar: SolarData,
    garage_solar: GarageSolarData,
}

impl Dashboard {
    pub fn apply(&mut self, update: Update, now: impl Into<Option<LocalDateTime>>) {
        let now = now.into();
        match update {
            Update::Heatpump(data) => self.status.heatpump_data = data,
            Update::HeatpumpPower(power) => self.status.heatpump_power = power,
            Update::HeatpumpBackupPower(power) => self.status.heatpump_power_buh = power,
            Update::HeatpumpCop(cop) => self.status.heatpump_cop = cop,
            Update::HeatpumpRecommend(recommend) => self.status.heatpump_recommend = recommend,
            Update::HeatpumpForce(force) => self.status.heatpump_force = force,
            Update::OutdoorSensor(sensor) => self.status.outdoor_sensor = sensor,
            Update::Solar(solar) => {
                self.solar = solar;
                self.status.battery_percentage = solar.battery_state_of_charge;
                self.status.battery_charge_current = solar.battery_charge_power;
                self.status.battery_discharge_current = solar.battery_discharge_power;
                self.status.battery_discharge_energy_today = solar.battery_discharge_energy_today;
                self.status.battery_charge_energy_today = solar.battery_charge_energy_today;
                self.update_combined_solar(now);
            }
            Update::GarageSolar(solar) => {
                self.garage_solar = solar;
                self.update_combined_solar(now);
            }
            Update::Grid(grid) => {
                self.status.grid = grid;
                if let Some(now) = now {
                    self.status
                        .grid_export_hourly
                        .append_value(grid.power_export_today, now);
                    self.status
                        .grid_import_hourly
                        .append_value(grid.power_import_today, now);
                }
            }
            Update::DailySummary(summary) => {
                if now.is_some_and(|now| !summary.is_for(now)) {
                    return;
                }

                self.status.solar_production_hourly = summary.solar_production;
                self.status.grid_import_hourly = summary.grid_import;
                self.status.grid_export_hourly = summary.grid_export;
                if let Some(now) = now {
                    self.status.solar_production_hourly.mark_restored(now);
                    self.status.grid_import_hourly.mark_restored(now);
                    self.status.grid_export_hourly.mark_restored(now);
                } else {
                    self.status
                        .solar_production_hourly
                        .mark_restored_without_time();
                    self.status.grid_import_hourly.mark_restored_without_time();
                    self.status.grid_export_hourly.mark_restored_without_time();
                }
            }
        }
    }

    fn update_combined_solar(&mut self, now: Option<LocalDateTime>) {
        self.status.solar_current_home = self.solar.pv_total_power();
        self.status.solar_current_garage = self.garage_solar.pv_total_power;
        self.status.solar_current =
            self.status.solar_current_home + self.status.solar_current_garage;
        self.status.solar_today = self.solar.energy_today + self.garage_solar.energy_today;
        if let Some(now) = now {
            self.status
                .solar_production_hourly
                .append_value(self.status.solar_today, now);
        }
    }
}

pub fn test_dashboard() -> Dashboard {
    let mut dashboard = Dashboard::default();
    dashboard.status.grid.power_export = 3000.0;
    dashboard.status.solar_current = 3000.0;
    dashboard.status.solar_current_home = 2200.0;
    dashboard.status.solar_current_garage = 800.0;
    dashboard.status.solar_today = 8.6;
    dashboard.status.solar_production_hourly.values[12] = 4600.0;
    dashboard.status.grid_export_hourly.values[12] = 1300.0;
    dashboard.status.grid_import_hourly.values[12] = 1700.0;
    dashboard.status.solar_production_hourly.values[13] = 4000.0;
    dashboard.status.grid_export_hourly.values[13] = 900.0;
    dashboard.status.solar_production_hourly.values[14] = 4500.0;
    dashboard.status.heatpump_power_buh = 3000;
    dashboard.status.heatpump_data.indoor_temperature = 23.4;
    dashboard.status.heatpump_data.dhw_temperature = 45.6;
    dashboard.status.heatpump_data.outdoor_temperature = 12.3;
    dashboard.status.outdoor_sensor.temperature = 13.3;
    dashboard.status.battery_percentage = 13.0;
    dashboard.status.battery_charge_current = 4400.0;
    dashboard
}

#[cfg(test)]
mod tests {
    use super::*;

    const MORNING: LocalDateTime = LocalDateTime::new(2026, 9, 9, 3, 10, 15);

    #[test]
    fn combines_home_pv_inputs_with_garage_production() {
        let mut dashboard = Dashboard::default();
        dashboard.apply(
            Update::Solar(SolarData {
                pv1_input_power: 1200.0,
                pv2_input_power: 1300.0,
                energy_today: 8.5,
                battery_discharge_power: 900.0,
                ..SolarData::default()
            }),
            MORNING,
        );
        dashboard.apply(
            Update::GarageSolar(GarageSolarData {
                pv_total_power: 750.0,
                energy_today: 2.25,
            }),
            MORNING,
        );

        assert_eq!(dashboard.status.solar_current_home, 2500.0);
        assert_eq!(dashboard.status.solar_current_garage, 750.0);
        assert_eq!(dashboard.status.solar_current, 3250.0);
        assert_eq!(dashboard.status.solar_today, 10.75);
    }

    #[test]
    fn unsynced_readings_update_live_data_without_initializing_hourly_buckets() {
        let mut dashboard = Dashboard::default();
        let heatpump = HeatpumpData {
            indoor_temperature: 21.0,
            outdoor_temperature: 12.0,
            dhw_temperature: 45.0,
        };
        let sensor = TemperatureData {
            temperature: 13.0,
            humidity: 65.0,
        };
        let grid = GridData {
            power_import: 500.0,
            power_export: 100.0,
            power_import_today: 4.0,
            power_export_today: 2.0,
            quarterly_peak_current: 1500.0,
            quarterly_peak_month: 2000.0,
            quarterly_peak_year: 2500.0,
        };
        for update in [
            Update::Heatpump(heatpump),
            Update::HeatpumpPower(1200),
            Update::HeatpumpBackupPower(3000),
            Update::HeatpumpCop(3.5),
            Update::HeatpumpRecommend(true),
            Update::HeatpumpForce(true),
            Update::OutdoorSensor(sensor),
            Update::Solar(SolarData {
                pv1_input_power: 1200.0,
                pv2_input_power: 1300.0,
                energy_today: 8.5,
                battery_charge_power: 400.0,
                battery_discharge_power: 200.0,
                battery_state_of_charge: 60.0,
                battery_discharge_energy_today: 1.5,
                battery_charge_energy_today: 2.5,
            }),
            Update::GarageSolar(GarageSolarData {
                pv_total_power: 750.0,
                energy_today: 2.25,
            }),
            Update::Grid(grid),
        ] {
            dashboard.apply(update, None);
            assert_eq!(
                dashboard.status.solar_production_hourly,
                HourlyData::default()
            );
            assert_eq!(dashboard.status.grid_import_hourly, HourlyData::default());
            assert_eq!(dashboard.status.grid_export_hourly, HourlyData::default());
        }

        assert_eq!(
            dashboard.status,
            EnergyStatus {
                grid,
                solar_current: 3250.0,
                solar_current_home: 2500.0,
                solar_current_garage: 750.0,
                solar_today: 10.75,
                battery_percentage: 60.0,
                battery_charge_current: 400.0,
                battery_discharge_current: 200.0,
                battery_discharge_energy_today: 1.5,
                battery_charge_energy_today: 2.5,
                heatpump_recommend: true,
                heatpump_force: true,
                heatpump_data: heatpump,
                heatpump_power: 1200,
                heatpump_power_buh: 3000,
                heatpump_cop: 3.5,
                outdoor_sensor: sensor,
                ..EnergyStatus::default()
            }
        );
    }

    #[test]
    fn first_synced_readings_establish_hourly_baselines() {
        // Either solar source can provide the first timestamped reading.
        for sync_home_first in [false, true] {
            let mut dashboard = Dashboard::default();
            let mut solar = SolarData {
                energy_today: 8.0,
                ..SolarData::default()
            };
            let mut garage = GarageSolarData {
                energy_today: 2.0,
                ..GarageSolarData::default()
            };
            let mut grid = GridData {
                power_import_today: 4.0,
                power_export_today: 2.0,
                ..GridData::default()
            };
            dashboard.apply(Update::Solar(solar), None);
            dashboard.apply(Update::GarageSolar(garage), None);
            dashboard.apply(Update::Grid(grid), None);

            for step in 0..2 {
                let solar_update = if sync_home_first {
                    solar.energy_today += 0.5;
                    Update::Solar(solar)
                } else {
                    garage.energy_today += 0.5;
                    Update::GarageSolar(garage)
                };
                grid.power_import_today += 0.25;
                grid.power_export_today += 0.5;
                dashboard.apply(solar_update, Some(MORNING));
                dashboard.apply(Update::Grid(grid), Some(MORNING));

                for (hourly, baseline, increment) in [
                    (&dashboard.status.solar_production_hourly, 10.5, 500.0),
                    (&dashboard.status.grid_import_hourly, 4.25, 250.0),
                    (&dashboard.status.grid_export_hourly, 2.5, 500.0),
                ] {
                    let mut baselines = [0.0; 24];
                    let mut values = [0.0; 24];
                    let mut present = [false; 24];
                    baselines[10] = baseline;
                    values[10] = f64::from(step) * increment;
                    present[10] = true;
                    assert_eq!(hourly.values_at_hour_start, baselines);
                    assert_eq!(hourly.values, values);
                    assert_eq!(hourly.baseline_present, present);
                    assert_eq!(hourly.last_update, Some(MORNING));
                }
            }
        }
    }

    #[test]
    fn restores_summary_and_continues_current_hour_updates() {
        let mut dashboard = Dashboard::default();
        let mut solar = HourlyData::default();
        solar.values_at_hour_start[10] = 21.5;
        solar.values[10] = 1200.0;
        let mut grid_import = HourlyData::default();
        grid_import.values_at_hour_start[10] = 4.0;
        grid_import.values[10] = 500.0;
        let mut grid_export = HourlyData::default();
        grid_export.values_at_hour_start[10] = 8.0;
        grid_export.values[10] = 700.0;

        dashboard.apply(
            Update::DailySummary(DailySummary {
                date: jiff::civil::date(2026, 9, 9),
                solar_production: solar,
                grid_import,
                grid_export,
            }),
            MORNING,
        );

        assert_eq!(dashboard.status.solar_production_hourly.values[10], 1200.0);
        dashboard.apply(
            Update::Solar(SolarData {
                energy_today: 22.5,
                ..SolarData::default()
            }),
            MORNING,
        );

        assert_eq!(dashboard.status.solar_today, 22.5);
        assert_eq!(
            dashboard
                .status
                .solar_production_hourly
                .values_at_hour_start[10],
            21.5
        );
        assert_eq!(
            dashboard.status.solar_production_hourly.last_update,
            Some(MORNING)
        );
        assert!(dashboard.status.solar_production_hourly.baseline_present[10]);
        assert_eq!(dashboard.status.solar_production_hourly.values[10], 1000.0);
        assert_eq!(dashboard.status.grid_import_hourly.values[10], 500.0);
        assert_eq!(dashboard.status.grid_export_hourly.values[10], 700.0);
    }

    #[test]
    fn ignores_summary_from_another_day() {
        let mut dashboard = Dashboard::default();
        dashboard.status.solar_production_hourly.values[3] = 42.0;
        dashboard.apply(
            Update::DailySummary(DailySummary {
                date: jiff::civil::date(2026, 9, 8),
                solar_production: HourlyData::default(),
                grid_import: HourlyData::default(),
                grid_export: HourlyData::default(),
            }),
            MORNING,
        );
        assert_eq!(dashboard.status.solar_production_hourly.values[3], 42.0);
    }

    #[test]
    fn hourly_data_handles_zero_baselines_and_counter_resets() {
        let mut data = HourlyData::default();
        data.append_value(0.0, MORNING);
        data.append_value(
            0.25,
            LocalDateTime {
                minute: 30,
                ..MORNING
            },
        );
        assert_eq!(data.values[10], 250.0);

        data.append_value(
            0.1,
            LocalDateTime {
                minute: 45,
                ..MORNING
            },
        );
        assert_eq!(data.values[10], 0.0);
        data.append_value(
            0.2,
            LocalDateTime {
                minute: 50,
                ..MORNING
            },
        );
        assert_eq!(data.values[10], 100.0);
    }

    #[test]
    fn first_reading_after_midnight_is_the_new_baseline() {
        let mut data = HourlyData::default();
        data.append_value(12.0, MORNING);
        data.append_value(
            12.5,
            LocalDateTime {
                minute: 45,
                ..MORNING
            },
        );
        let tomorrow = LocalDateTime::new(2026, 9, 10, 4, 0, 1);
        data.append_value(0.1, tomorrow);

        assert_eq!(data.values, [0.0; 24]);
        assert_eq!(data.values_at_hour_start[0], 0.1);
        data.append_value(
            0.3,
            LocalDateTime {
                minute: 30,
                ..tomorrow
            },
        );
        assert!((data.values[0] - 200.0).abs() < 0.000_001);
    }
}
