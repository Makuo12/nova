#![no_std]
pub mod state;
pub mod task;
pub mod utils;
pub mod constant;
pub mod ecrypt;


use core::cell::RefCell;

use bt_hci::{cmd::status::ReadRssi, controller::ControllerCmdSync};
use constant::{contain_pockets, ENCRYPTED_DEVICE_UUID, ENCRYPTION_CONNECT_MSG, ENCRYPTION_KEY, ENCRYPTION_KEY_PRICE, XFPO, XFUG, XIU0, XMU3, XVU2};
use ecrypt::{confirm, decryption_for_connect, encryption_for_price};
use embassy_futures::select::select;
use embassy_sync::{blocking_mutex::{raw::NoopRawMutex, CriticalSectionMutex, Mutex, NoopMutex}};
use embassy_time::{Duration, Instant, Timer};
use esp_hal::{aes::{Aes, Mode}, delay::Delay};
use esp_println::{print, println};


use log::{info, warn};
use state::{KeypadFuture, MutexBool, MutexConnection, MutexReadContent, MutexWaker, ReadState, SenderChannelChar};
use trouble_host::prelude::*;


/// Max number of connections
const CONNECTIONS_MAX: usize = 1;

/// Max number of L2CAP channels.
const L2CAP_CHANNELS_MAX: usize = 2; // Signal + att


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
    return [0; 16];
}

async fn modify_connect_success(action: bool, connection_success: &MutexBool) {
    {
        *connection_success.lock().await = action
    }
}


/// Run the BLE stack.
pub async fn run<C, const L2CAP_MTU: usize>(
    keypad_future: &'static MutexWaker,
    connection_success: &'static MutexBool,
    read_content: &'static MutexReadContent,
    channel_sender: SenderChannelChar,
    controller: C, mut aes: Aes<'_>,)
where
    C: Controller + ControllerCmdSync<ReadRssi>,
{
    // Using a fixed "random" address can be useful for testing. In real scenarios, one would
    // use e.g. the MAC 6 byte array as the address (how to get that varies by the platform).
    let address: Address = Address::random([0xff, 0x8f, 0x1a, 0x05, 0xe4, 0xff]);
    info!("Our address = {:?}", address);

    let mut resources: HostResources<CONNECTIONS_MAX, L2CAP_CHANNELS_MAX, L2CAP_MTU> = HostResources::new();
    let stack = trouble_host::new(controller, &mut resources).set_random_address(address);
    let Host {
        peripheral, runner, ..
    } = stack.build();

    info!("Starting advertising and GATT service");
    let server = Server::new_with_config(GapConfig::Peripheral(PeripheralConfig {
        name: "X-minister",
        appearance: &appearance::power_device::GENERIC_POWER_DEVICE,
    }))
    .unwrap();
    let result = select(
        ble_task(runner), 
        handle_advertise(&server, peripheral, &stack,
            keypad_future, connection_success, read_content, &mut aes,
        channel_sender))
    .await;
    match result {
        embassy_futures::select::Either::First(_) => {
            println!("had an error")
        },
        embassy_futures::select::Either::Second(_) => {
            println!("done with conn");
        },
    }
    // info!("result end: {:?}", result)
}
async fn handle_advertise<C>(server: &Server<'_>, 
mut peripheral: Peripheral<'_, C>, stack: &Stack<'_, C>,
keypad_state: &'static MutexWaker,
connection_success: &'static MutexBool,
read_content: &'static MutexReadContent,
aes: &mut Aes<'_>,
channel_sender: SenderChannelChar)  -> bool
where C: Controller + ControllerCmdSync<ReadRssi>{
    let delay = Delay::new();
    let mut can_connect = false;
    let mut chatacter = ' ';
    
    loop {
        // Reset any connection state here
        match advertise("X-minister", &mut peripheral).await {
            Ok(conn) => {
                delay.delay_millis(100);
                if let Ok(rssi) = conn.rssi(stack).await {
                    // info!("[custom_task] RSSI: {:?}", rssi);
                    if !can_connect {
                        {
                            keypad_state.lock(|keypad| {
                                let can_type = keypad.borrow().can_type;
                                can_connect = !can_type;
                            })
                        }
                    }
                    if rssi < -35 || rssi == 0 || !can_connect{
                        conn.next().await;
                        continue;
                    } else {
                        // Lets check the connection length
                        // set up tasks when the connection is established to a central, so they don't run when no one is connected.
                        let a = gatt_events_task(
                            &server, &conn, aes, connection_success,
                        read_content, &mut chatacter);
                        let t = timeout(&conn);
                        // let b = custom_task(&server, &conn, stack);
                        // run until any task ends (usually because the connection has been closed),
                        // then return to advertising state.
                        match select(a, t).await {
                            embassy_futures::select::Either::First(_) => {
                                {
                                    channel_sender.send(chatacter).await;
                                }
                                {
                                    keypad_state.lock(|keypad| {
                                        let mut state_control = keypad.borrow_mut();
                                        state_control.can_type = true;
                                        if let Some(waker) = state_control.waker.as_ref() {
                                            waker.wake_by_ref();
                                        }
                                    })
                                }
                                println!("Done");
                                can_connect = false;
                                // Timer::after(Duration::from_secs(2)).await;
                                // return true;
                            },
                            embassy_futures::select::Either::Second(_) => {
                                {
                                    channel_sender.send(chatacter).await;
                                }
                                {
                                    keypad_state.lock(|keypad| {
                                        let mut state_control = keypad.borrow_mut();
                                        state_control.can_type = true;
                                        if let Some(waker) = state_control.waker.as_ref() {
                                            waker.wake_by_ref();
                                        }
                                    })
                                }
                                can_connect = false;
                                println!("Timed out");
                                
                                // Timer::after(Duration::from_secs(2)).await;
                                // return true;
                            },

                        };
                        println!("done 1");
                        // return true;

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
/// 
async fn ble_task<C: Controller>(mut runner: Runner<'_, C>) -> bool{
    loop {
        let val = match runner.run().await {
            Ok(v) => {
                println!("val: {}", v);
                panic!("[ble_task] error");
            },
            Err(e) => {
                info!("error: {:?}", e);
                panic!("[ble_task] error");
            }
        };
        if let Err(e) = runner.run().await {
            match e {
                BleHostError::Controller(_) => {
                    info!("controller");
                    panic!("2");
                },
                BleHostError::BleHost(error) => {
                    info!("ble_error: {:?}", error);
                    panic!("[ble_task] error");
                },
            }
        }
    }
}

struct Handler {
}

impl EventHandler for Handler {
}



/// Stream Events until the connection closes.
///
/// This function will handle the GATT events and process them.
/// This is how we interact with read and write requests.
async fn gatt_events_task(server: &Server<'_>, conn: &Connection<'_>, 
aes: &mut Aes<'_>,
connection_success: &'static MutexBool,
read_content: &'static MutexReadContent, character: &mut char) -> Result<(), Error> {
    let level = server.battery_service.level;
    let mut status = server.battery_service.status;
    loop {
        match conn.next().await {
            ConnectionEvent::Disconnected { reason } => {
                info!("[gatt] disconnected: {:?}", reason);
                break;
            }
            ConnectionEvent::Gatt { data } => {
                match data.process(server).await {
                    Ok(Some(event)) => {
                        match &event {
                            GattEvent::Read(event) => {
                                if event.handle() == level.handle {
                                    let value = server.get(&level);
                                    info!("[gatt] Read Event to Level Characteristic: {:?}", value);
                                } else if event.handle() == status.handle {
                                    let value = server.get(&status);
                                    info!("[gatt] Read Event to Status Characteristic: {:?}", value);
                                    let success;
                                    {
                                        let result = *connection_success.lock().await;
                                        success = result;
                                    }
                                    if success {
                                        info!("has read success");
                                        handle_read_state(&mut status, server, read_content, aes).await;
                                        {
                                            let mut read = read_content.lock().await;
                                            if read.state == ReadState::Done {
                                                read.state = ReadState::Price;
                                                *character = 'M';
                                                conn.disconnect();
                                                generic_delay(embassy_time::Delay).await;
                                                info!("makuo is cool");
                                            // break;
                                            }
                                            info!("done 2");
                                        }
                                    } else {
                                        info!("has not read success");
                                        *character = 'T';
                                        conn.disconnect();
                                        generic_delay(embassy_time::Delay).await;
                                        continue;
                                    }
                                }
                            }
                            GattEvent::Write(event) => {
                                if event.handle() == level.handle {
                                    info!("[gatt] Write Event to Level Characteristic: {:?}", event.data());
                                } else if event.handle() == status.handle {
                                    info!("[gatt] Write Event to Status Characteristic: {:?}", event.data());
                                    if event.data().len() != 16 || !contain_pockets(aes, event.data())  {
                                        *character = 'T';
                                        // conn.next().await;
                                        generic_delay(embassy_time::Delay).await;
                                    } else {
                                        {
                                            if *connection_success.lock().await {
                                                modify_read_state(event.data(), read_content).await;
                                            } else {
                                                let mut data: [u8; 16] = [0; 16];
                                                for d in event.data().iter().enumerate() {
                                                    data[d.0] = *d.1;
                                                }
                                                let plaintext = decryption_for_connect(aes, &mut data);
                                                confirm(plaintext, connection_success).await;
                                                }
                                        }
                                    }
                                }
                            }
                        }

                        // This step is also performed at drop(), but writing it explicitly is necessary
                        // in order to ensure reply is sent.
                        match event.accept() {
                            Ok(reply) => {
                                reply.send().await;
                            }
                            Err(e) => {
                                warn!("[gatt] error sending response: {:?}", e);
                            }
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
    info!("[adv]  advertising");
    let conn = advertiser.accept().await.unwrap();
    info!("[adv] connection established");
    Ok(conn)
}

/// Example task to use the BLE notifier interface.
/// This task will notify the connected central of a counter value every 2 seconds.
/// It will also read the RSSI value every 2 seconds.
/// and will stop when the connection is closed by the central or an error occurs.
async fn custom_task<C: Controller + ControllerCmdSync<ReadRssi>>
(server: &Server<'_>, conn: &Connection<'_>, stack: &Stack<'_, C>) {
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

// This function will disccount the connection if still connected after 10 seconds
async fn timeout(conn: &Connection<'_>) {
    Timer::after_secs(5).await;
    println!("running timeout");
    if conn.is_connected() {
        conn.disconnect();
    } else {
        println!("not connected")
    }
    generic_delay(embassy_time::Delay).await;
}

async fn generic_delay<D: embedded_hal_async::delay::DelayNs>(mut delay: D) {
    delay.delay_ms(1000).await;
}

pub async fn modify_read_state(data: &[u8], read_content: &'static MutexReadContent) {
    if data.len() >= 16 {  // Changed from 4 to 16 since all constants are 16 bytes
        // Check if data exactly matches any constant
        if data == XFPO.as_slice() {
            println!("Matched XFPO - going to FirstPartSecret");
            {
                read_content.lock().await.state = ReadState::FirstPartSecret;
            }
        } else if data == XFUG.as_slice() {
            {
                read_content.lock().await.state = ReadState::SecondPartSecret;
            }
        } else if data == XVU2.as_slice() {
            println!("Matched XVU2 - going to ThirdPartSecret");
            {
                read_content.lock().await.state = ReadState::ThirdPartSecret;
            }
        } else if data == XIU0.as_slice() {
            println!("Matched XIU0 - going to FourthPartSecret");
            {
                read_content.lock().await.state = ReadState::FourthPartSecret;
            }
        } else if data == XMU3.as_slice() {
            println!("Matched XMU3 - going to Done");
            {
                read_content.lock().await.state = ReadState::Done;
            }
        } else {
            // Print what was actually received to debug
            println!("No match found. Received array: {:?}", data);
            println!("Expected XFUG: {:?}", XFUG);
        }
    } else {
        println!("Data too short: {} bytes", data.len());
    }
}

async fn handle_read_state(
    status: &mut Characteristic<[u8; 16]>, server: &Server<'_>,
    read_content: &'static MutexReadContent, aes:&mut Aes<'_>) {
    
        let read = read_content.lock().await;
        match read.state {
            ReadState::Price => {
                // TODO: Implement logic to read the price from the server
                {
                    let mut data = read;
                    if let Some(data) = data.content.as_mut() {
                        let data = encryption_for_price(aes, data);
                        status.set(server, data).unwrap();
                    } else {
                        println!("Data not sent {:?}", data);
                        status.set(server, &[b'a'; 16]).unwrap();
                    }
                }
                // Update the characteristic with fresh data
            },
            ReadState::FirstPartSecret => {
                // TODO: Implement logic to read the price from the server
                let mut data: [u8; 16] = [b'f'; 16];
                for (index, id) in ENCRYPTED_DEVICE_UUID[..16].iter().enumerate() {
                    data[index] = *id;
                }
                println!("Data sent {:?}", data);
                match status.set(server, &data) {
                    Ok(_) => println!("Successfully set data to b'1"),
                    Err(e) => println!("Failed to set data: 1 {:?}", e),
                }
            },
            ReadState::SecondPartSecret => {
                let mut data: [u8; 16] = [b'b'; 16];
                for (index, id) in ENCRYPTED_DEVICE_UUID[16..32].iter().enumerate() {
                    data[index] = *id;
                }
                match status.set(server, &data) {
                    Ok(_) => println!("Successfully set data to b'2"),
                    Err(e) => println!("Failed to set data: 2{:?}", e),
                }
            },
            ReadState::ThirdPartSecret => {
                let mut data: [u8; 16] = [b'c'; 16];
                for (index, id) in ENCRYPTED_DEVICE_UUID[32..48].iter().enumerate() {
                    data[index] = *id;
                }
                match status.set(server, &data) {
                    Ok(_) => println!("Successfully set data to b'3"),
                    Err(e) => println!("Failed to set data: 3 {:?}", e),
                }
            },
            ReadState::FourthPartSecret => {
                let mut data: [u8; 16] = [b'd'; 16];
                for (index, id) in ENCRYPTED_DEVICE_UUID[48..].iter().enumerate() {
                    data[index] = *id;
                }
                match status.set(server, &data) {
                    Ok(_) => println!("Successfully set data to b'4"),
                    Err(e) => println!("Failed to set data: 4 {:?}", e),
                }
            },
            ReadState::Done => {
                println!("Has read complete data");
            }
        }
}
