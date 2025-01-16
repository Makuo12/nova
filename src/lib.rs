#![no_std]
pub mod state;
use core::sync::atomic::Ordering;

use bt_hci::{cmd::status::ReadRssi, controller::ControllerCmdSync};
use embassy_futures::{join::join, select::select};
use embassy_time::{Duration, Timer};
use esp_hal::{aes::{Aes, Mode}, delay::Delay};
use esp_println::println;
use log::{info, warn};
use state::{Connect, BLE_ACTIONS, READ_DATA};
use trouble_host::prelude::*;


/// Size of L2CAP packets (ATT MTU is this - 4)
/// 
/// Size of L2CAP packets
#[cfg(not(feature = "esp"))]
pub const L2CAP_MTU: usize = 251;
#[cfg(feature = "esp")]
// Some esp chips only accept an MTU >= 1017
pub const L2CAP_MTU: usize = 1017;

/// Max number of connections
const CONNECTIONS_MAX: usize = 1;

/// Max number of L2CAP channels.
const L2CAP_CHANNELS_MAX: usize = 2; // Signal + att


type Resources<C> = HostResources<C, CONNECTIONS_MAX, L2CAP_CHANNELS_MAX, L2CAP_MTU>;

// GATT Server definition
#[gatt_server]
struct Server {
    battery_service: BatteryService,
}

/// Battery service
#[gatt_service(uuid = service::BINARY_SENSOR)]
struct BatteryService {
    /// Battery Level
    #[descriptor(uuid = descriptors::VALID_RANGE, read, value = [0, 100])]
    #[descriptor(uuid = descriptors::MEASUREMENT_DESCRIPTION, read, value = "Battery Level")]
    #[characteristic(uuid = characteristic::BATTERY_LEVEL, read, notify, value = 10)]
    level: u8,
    #[characteristic(uuid = "408813df-5dd4-1f87-ec11-cdb001100000", write, write_without_response, read, notify, value=read_on())]
    status: [u8; 16],
}
fn read_on() -> [u8; 16] {
    let plain_text: [u8; 16] = *b"I like christian";
    let standard_text = *b"I want christian";
    if BLE_ACTIONS.load(Ordering::Relaxed) {
        standard_text
    } else {
        plain_text
    }
}

fn modify_ble_action(action: bool) {
    BLE_ACTIONS.store(action, Ordering::Relaxed);
}


/// Run the BLE stack.
pub async fn run<C>(controller: C, connect: Connect)
where
    C: Controller + ControllerCmdSync<ReadRssi>,
{
    // Using a fixed "random" address can be useful for testing. In real scenarios, one would
    // use e.g. the MAC 6 byte array as the address (how to get that varies by the platform).
    let address = Address::random([0x41, 0x5A, 0xE3, 0x1E, 0x83, 0xE7]);
    info!("Our address = {:?}", address);

    let mut resources = Resources::new(PacketQos::None);
    let (stack, mut peripheral, _, runner) = trouble_host::new(controller, &mut resources)
        .set_random_address(address)
        .build();

    info!("Starting advertising and GATT service");
    let server = Server::new_with_config(GapConfig::Peripheral(PeripheralConfig {
        name: "X-minister",
        appearance: &appearance::power_device::GENERIC_POWER_DEVICE,
    }))
    .unwrap();
    let plaintext: [u8; 16] = *b"I like christian";
    let keybuf = *b"Dancing in stars";
    let result = join(ble_task(runner), handle_advertise(&server, &mut peripheral, stack, &plaintext, connect))
    .await;
    info!("result end: {:?}", result)
}
async fn handle_advertise<C>(server: &Server<'_>, 
peripheral: &mut Peripheral<'_, C>, stack:Stack<'_, C>,
plaintext: &[u8; 16],
connect: Connect) 
where C: Controller + ControllerCmdSync<ReadRssi> {
    let delay = Delay::new();
    loop {
        connect.await;
        match advertise("X-minister", peripheral).await {
            Ok(conn) => {
                delay.delay_millis(100);
                if let Ok(rssi) = conn.rssi(stack).await {
                    info!("[custom_task] RSSI: {:?}", rssi);
                    if rssi < -35 || rssi == 0 {
                        conn.next().await;
                        continue;
                    } else {
                        // Lets check the connection length
                        // set up tasks when the connection is established to a central, so they don't run when no one is connected.
                        let a = gatt_events_task(
                            &server, &conn, &plaintext);
                        let b = custom_task(&server, &conn, stack);
                        // run until any task ends (usually because the connection has been closed),
                        // then return to advertising state.
                        select(a, b).await;
                        // if conn.is_connected() {
                        //     conn.next().await;
                        // }
                        Timer::after(Duration::from_secs(2)).await;
                    }
                }
            }
            Err(e) => {
                panic!("[adv] error: {:?}", e);
            }
        }
    }
}
/// This is a background task that is required to run forever alongside any other BLE tasks.
///
/// ## Alternative
///
/// If you didn't require this to be generic for your application, you could statically spawn this with i.e.
///
/// ```rust [ignore]
///
/// #[embassy_executor::task]
/// async fn ble_task(mut runner: Runner<'static, SoftdeviceController<'static>>) {
///     runner.run().await;
/// }
///
/// spawner.must_spawn(ble_task(runner));
/// ```
/// 
async fn ble_task<C: Controller>(mut runner: Runner<'_, C>) {
    loop {
        if let Err(e) = runner.run().await {
            #[cfg(feature = "defmt")]
            let e = defmt::Debug2Format(&e);
            warn!("[ble_task] error: {:?}", e);
        }
    }
}


/// Stream Events until the connection closes.
///
/// This function will handle the GATT events and process them.
/// This is how we interact with read and write requests.
async fn gatt_events_task(server: &Server<'_>, conn: &Connection<'_>, 
plaintext: &[u8; 16]) -> Result<(), Error> {
    let level = server.battery_service.level;
    let status = server.battery_service.status;
    loop {
        match conn.next().await {
            ConnectionEvent::Disconnected { reason } => {
                info!("[gatt] disconnected: {:?}", reason);
                break;
            }
            ConnectionEvent::Gatt { data } => {
                match data.process(server).await {
                    // Server processing emits
                    Ok(Some(GattEvent::Read(event))) => {
                        if event.handle() == level.handle {
                            let value = server.get(&level);
                            info!("[gatt] Read Event to Level Characteristic: {:?}", value);
                        } else if event.handle() == status.handle {
                            let value = server.get(&status);
                            info!("[gatt] Read Event to Status Characteristic: {:?}", value);
                            if BLE_ACTIONS.load(Ordering::Relaxed) {
                                println!("Has read data");
                                READ_DATA.store(true, Ordering::SeqCst);
                                break;
                            }
                        }
                    }
                    Ok(Some(GattEvent::Write(event))) => {
                        if event.handle() == level.handle {
                            info!("[gatt] Write Event to Level Characteristic: {:?}", event.data());
                        } else if event.handle() == status.handle {
                            modify_ble_action(true);
                            info!("[gatt] Write Event to Level Characteristic: {:?}", event.data());
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        warn!("[gatt] error processing event: {:?}", e);
                    }
                }
            }
        }
    }
    info!("[gatt] task finished");
    Ok(())
}

/// Create an advertiser to use to connect to a BLE Central, and wait for it to connect.
async fn advertise<'a, C: Controller>(
    name: &'a str,
    peripheral: &mut Peripheral<'a, C>,
) -> Result<Connection<'a>, BleHostError<C::Error>> {
    let mut advertiser_data = [0; 31];
    AdStructure::encode_slice(
        &[
            AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
            // 0x183b
            AdStructure::ServiceUuids16(&[Uuid::Uuid16([0x3b, 0x18])]),
            AdStructure::CompleteLocalName(name.as_bytes()),
        ],
        &mut advertiser_data[..],
    )?;
    let advertiser = peripheral
        .advertise(
            &Default::default(),
            Advertisement::ConnectableScannableUndirected {
                adv_data: &advertiser_data[..],
                scan_data: &[],
            },
        )
        .await?;
    info!("[adv] advertising");
    let conn = advertiser.accept().await?;
    info!("[adv] connection established");
    Ok(conn)
}

/// Example task to use the BLE notifier interface.
/// This task will notify the connected central of a counter value every 2 seconds.
/// It will also read the RSSI value every 2 seconds.
/// and will stop when the connection is closed by the central or an error occurs.
async fn custom_task<C: Controller + ControllerCmdSync<ReadRssi>>
(server: &Server<'_>, conn: &Connection<'_>, stack: Stack<'_, C>) {
    let mut tick: u8 = 0;
    let level = server.battery_service.level;
    loop {
        tick = tick.wrapping_add(1);
        info!("[custom_task] notifying connection of tick {}", tick);
        if level.notify(server, conn, &tick).await.is_err() {
            info!("[custom_task] error notifying connection");
            break;
        };
        // read RSSI (Received Signal Strength Indicator) of the connection.
        if let Ok(rssi) = conn.rssi(stack).await {
            info!("[custom_task] RSSI: {:?}", rssi);
        } else {
            info!("[custom_task] error getting RSSI");
            break;
        };
        Timer::after_secs(2).await;
    }
}

fn encryption(mut aes: Aes<'_>, keybuf: [u8; 16], plaintext: [u8; 16]) -> [u8; 16] {
    let mut block = [0_u8; 16];
    block[..plaintext.len()].copy_from_slice(&plaintext);
    
    // let mut aes = Aes::new(peripherals.AES);
    aes.process(&mut block, Mode::Encryption256, keybuf);
    
    // The encryption happens in-place, so the ciphertext is in `block`
    
    aes.process(&mut block, Mode::Decryption256, keybuf);
    
    // The decryption happens in-place, so the plaintext is in `block`
    return block;
}
