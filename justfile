set shell := ["bash", "-euo", "pipefail", "-c"]

esp_target := "xtensa-esp32s3-none-elf"
simulator_tap := "tap-energy"
simulator_subnet := "192.168.69.0/24"
simulator_gateway := "192.168.69.1/24"
simulator_mqtt := "192.168.1.13"
simulator_dns := "192.168.1.1"
simulator_mqtt_port := "8883"

firmware-lock:
    cargo generate-lockfile

firmware-format:
    cargo fmt --all

firmware-fmt:
    cargo fmt --all -- --check

firmware-check:
    cargo check -p energydisplay-firmware --target {{esp_target}} --locked -Z build-std=core,alloc

firmware-build:
    cargo build -p energydisplay-firmware --target {{esp_target}} --release -Z build-std=core,alloc

firmware-build-debug:
    cargo build -p energydisplay-firmware --target {{esp_target}} --features=debug --release -Z build-std=core,alloc

firmware-ota-image: firmware-build
    espflash save-image --chip esp32s3 --flash-size 16mb --partition-table firmware/partitions.csv --target-app-partition ota_0 target/{{esp_target}}/release/energydisplay-firmware target/{{esp_target}}/release/energydisplay-firmware.bin

ota-push host="energydisplay.fritz.box": firmware-ota-image
    python3 tools/ota_push.py {{quote(host)}} target/{{esp_target}}/release/energydisplay-firmware.bin

firmware-flash:
    build_id="$(date -u +%Y%m%dT%H%M%S.%NZ)"; echo "Building firmware build_id=$build_id"; ENERGY_DISPLAY_BUILD_ID="$build_id" cargo build -p energydisplay-firmware --target {{esp_target}} --release --locked -Z build-std=core,alloc; sha256sum target/{{esp_target}}/release/energydisplay-firmware; espflash flash --partition-table firmware/partitions.csv --target-app-partition factory --erase-parts otadata --monitor target/{{esp_target}}/release/energydisplay-firmware

firmware-flash-debug:
    build_id="$(date -u +%Y%m%dT%H%M%S.%NZ)"; echo "Building debug firmware build_id=$build_id"; ENERGY_DISPLAY_BUILD_ID="$build_id" cargo build -p energydisplay-firmware --target {{esp_target}} --features=debug --release --locked -Z build-std=core,alloc; sha256sum target/{{esp_target}}/release/energydisplay-firmware; espflash flash --partition-table firmware/partitions.csv --target-app-partition factory --erase-parts otadata --monitor target/{{esp_target}}/release/energydisplay-firmware

firmware-validate: firmware-fmt firmware-check

monitor:
    espflash monitor --chip esp32s3 --skip-update-check


simulator-tap-up:
    #!/usr/bin/env bash
    set -euo pipefail
    subnet={{simulator_subnet}}
    mqtt={{simulator_mqtt}}
    dns={{simulator_dns}}
    mqtt_port={{simulator_mqtt_port}}
    sudo ip link delete {{simulator_tap}} 2>/dev/null || true
    sudo ip tuntap add dev {{simulator_tap}} mode tap user "$USER"
    sudo ip addr replace {{simulator_gateway}} dev {{simulator_tap}}
    sudo ip link set {{simulator_tap}} up
    sudo sysctl -w net.ipv4.ip_forward=1
    add_rule() {
        local table="$1" chain="$2"
        shift 2
        sudo iptables -t "$table" -C "$chain" "$@" 2>/dev/null || sudo iptables -t "$table" -A "$chain" "$@"
    }
    for endpoint in "$mqtt" "$dns"; do
        add_rule nat POSTROUTING -s "$subnet" -d "$endpoint/32" -j MASQUERADE
        add_rule filter FORWARD -o {{simulator_tap}} -d "$subnet" -s "$endpoint/32" -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT
    done
    add_rule filter FORWARD -i {{simulator_tap}} -s "$subnet" -d "$mqtt/32" -p tcp --dport "$mqtt_port" -j ACCEPT
    add_rule filter FORWARD -i {{simulator_tap}} -s "$subnet" -d "$dns/32" -p udp --dport 53 -j ACCEPT

simulator-tap-down:
    #!/usr/bin/env bash
    set -euo pipefail
    subnet={{simulator_subnet}}
    mqtt={{simulator_mqtt}}
    dns={{simulator_dns}}
    mqtt_port={{simulator_mqtt_port}}
    sudo iptables -D FORWARD -i {{simulator_tap}} -s "$subnet" -d "$dns/32" -p udp --dport 53 -j ACCEPT 2>/dev/null || true
    sudo iptables -D FORWARD -i {{simulator_tap}} -s "$subnet" -d "$mqtt/32" -p tcp --dport "$mqtt_port" -j ACCEPT 2>/dev/null || true
    for endpoint in "$mqtt" "$dns"; do
        sudo iptables -D FORWARD -o {{simulator_tap}} -d "$subnet" -s "$endpoint/32" -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT 2>/dev/null || true
        sudo iptables -t nat -D POSTROUTING -s "$subnet" -d "$endpoint/32" -j MASQUERADE 2>/dev/null || true
    done
    sudo ip link delete {{simulator_tap}} 2>/dev/null || true

simulator-run:
    cargo run -p energydisplay-simulator --locked

simulator-check:
    cargo test -p dashboard-core --locked
    cargo test -p energydisplay-firmware --lib --locked
    cargo test -p energydisplay-simulator --locked

render-perf:
    cargo bench -p dashboard-core --bench render --locked

validate: firmware-validate

test: validate simulator-check

build: firmware-build

flash: firmware-flash
flash-debug: firmware-flash-debug

sim: simulator-tap-up
    trap 'just simulator-tap-down' EXIT; cargo run -p energydisplay-simulator --locked
