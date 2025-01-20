# ESP32 BLE Communication Project

A Rust-based implementation of Bluetooth Low Energy (BLE) communication between an ESP32 microcontroller and mobile devices.

## Features

- Bidirectional data transmission between ESP32 and mobile devices via BLE
- Low power consumption optimized for battery-powered applications
- Written in Rust for memory safety and performance
- Custom BLE service and characteristic definitions
- Asynchronous communication handling

## Prerequisites

- Rust (latest stable version)
- ESP-IDF (version 4.4 or later)
- `cargo-espflash` for flashing to ESP32
- Mobile device with BLE capability

## Installation

1. Clone the repository:

```bash
git clone https://github.com/makuo12/link-x
cd esp32-ble-rust
```

2. Install the required tools:

```bash
cargo install cargo-espflash
rustup target add xtensa-esp32-none-elf
```

3. Build the project:

```bash
cargo build
```

## Hardware Setup

- ESP32 development board
- USB cable for programming
- Power supply (USB or battery)

## Usage

1. Flash the firmware to your ESP32:

```bash
cargo espflash flash
```

2. Monitor the serial output:

```bash
cargo espflash monitor
```

3. Use a BLE scanner app on your mobile device to discover and connect to the ESP32.

## Project Structure

```
<!-- src/
├── main.rs          # Application entry point
├── ble/
│   ├── mod.rs       # BLE module configuration
│   ├── service.rs   # Custom service definitions
│   └── handler.rs   # Event handling
├── config/
│   └── mod.rs       # Project configuration
└── utils/
    └── mod.rs       # Utility functions -->
```

## BLE Service Specification

The project implements the following BLE services and characteristics:

- Service UUID: `00000000-0000-1000-8000-00805f9b34fb`
  - Characteristic UUID (Read/Write): `00000001-0000-1000-8000-00805f9b34fb`
  - Characteristic UUID (Notify): `00000002-0000-1000-8000-00805f9b34fb`

## Configuration

Edit `config/mod.rs` to modify:

- Device name
- Service UUIDs
- Transmission parameters
- Power settings

## Contributing

1. Fork the repository
2. Create a feature branch
3. Commit your changes
4. Push to the branch
5. Open a Pull Request

## Troubleshooting

Common issues and solutions:

1. Connection failures:
   - Ensure BLE is enabled on your mobile device
   - Check ESP32 power supply
   - Verify correct UUIDs in mobile app

2. Build errors:
   - Update Rust and ESP-IDF
   - Check target architecture settings
   - Verify dependencies in `Cargo.toml`

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

## Contact

- Author: [Your Name]
- Email: [your.email@example.com]
- GitHub: [@yourusername]

## Acknowledgments

- ESP-RS community for Rust support on ESP32
- Bluetooth SIG for BLE specifications
- [Any other acknowledgments]
