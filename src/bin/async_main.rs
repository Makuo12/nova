#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use bt_hci::controller::ExternalController;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::{delay::Delay, gpio::{Input, Output, Pull::{self, Up}}, peripherals::{BT, RADIO_CLK, RNG, TIMG0}, prelude::*, rtc_cntl::Rtc};
use esp_println::println;
use esp_wifi::{ble::controller::BleConnector, EspWifiController};
use link::{run, STARTED, STATUS};
use log::info;


extern crate alloc;
#[main]
async fn main(spawner: Spawner) {
    let peripherals = esp_hal::init({
        let mut config = esp_hal::Config::default();
        config.cpu_clock = CpuClock::max();
        config
    });

    esp_alloc::heap_allocator!(72 * 1024);

    esp_println::logger::init_logger_from_env();

    let timer0 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG1);
    esp_hal_embassy::init(timer0.timer0);

    info!("Embassy initialized!");

    // let timer1 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG0);
    // let init = esp_wifi::init(
    //     timer1.timer0,
    //     esp_hal::rng::Rng::new(peripherals.RNG),
    //     peripherals.RADIO_CLK,
    // )
    // .unwrap();
    let timer1 = peripherals.TIMG0;
    let rng = peripherals.RNG;
    let radio_clk = peripherals.RADIO_CLK;
    let bluetooth = peripherals.BT;
// Enable GPIO Interrupts
    esp_hal::interrupt::enable(
        esp_hal::peripherals::Interrupt::GPIO,
        esp_hal::interrupt::Priority::Priority1,
    )
    .unwrap();
    let pin_4 = Input::new(peripherals.GPIO4, Up);
    spawner.spawn(press_button(pin_4)).unwrap();
    spawner.spawn(ble_connect(timer1, rng, radio_clk, bluetooth)).unwrap();
    // spawner.spawn(ble_connect(connector)).unwrap();
    let mut rtc = Rtc::new(peripherals.LPWR);
    let pin_0 = Output::new(peripherals.GPIO0, esp_hal::gpio::Level::Low);
    let pin_12 = Input::new(peripherals.GPIO12, Up);
    let mut pin_15 = Output::new(peripherals.GPIO15, esp_hal::gpio::Level::Low);
    let mut trig_pin = pin_0;
    let mut echo_pin = pin_12;
    let sound_velocity = 345.0;
    let mut delay = Delay::new();
    let mut count: u8 = 0;
    // TODO: Spawn some tasks
    // let _ = spawner;
    // let mut count= 0;
    loop {
        // println!("loging");
        while STARTED.load(core::sync::atomic::Ordering::Relaxed) != 1 {
            Timer::after(Duration::from_millis(100)).await;
        } 
        let result = get_sonar(&mut trig_pin, &mut echo_pin, &mut delay, &mut rtc, sound_velocity).await;
        if count >= 4 {
            STATUS.store(1, Ordering::Relaxed);
            count = 0;
            pin_15.set_high();
            println!("result {}", result);
            println!("count {}", count);
        } else {
            if result < 3.0 {
                count = count.wrapping_add(1);
                println!("count 2 {}", count);
                println!("{}", result);
            } else {
                if count > 0 {
                    count = count - 1;
                    println!("count 3 {}", count);
                    println!("{}", result);
                }
            }
            pin_15.set_low();
        }
        // if result < 5.0 {
        //     pin_15.set_high();
        //     // delay.delay_millis(100);
        //     println!("{}", result);
        // } else {
        //     pin_15.set_low();
        // }
        Timer::after(Duration::from_millis(100)).await;
    }

    // for inspiration have a look at the examples at https://github.com/esp-rs/esp-hal/tree/v0.22.0/examples/src/bin
}



#[embassy_executor::task]
async fn press_button(mut button: Input<'static>) {
    loop {
        button.wait_for_falling_edge().await;
        esp_println::println!("Button Pressed!");
        // Retrieve Delay Global Variable
        STATUS.store(1, core::sync::atomic::Ordering::Relaxed);
    }
}


#[embassy_executor::task]
async fn ble_connect(timer1: TIMG0, rng: RNG, clk: RADIO_CLK, bluetooth: BT) {
    let timer1 = esp_hal::timer::timg::TimerGroup::new(timer1);
    let init = esp_wifi::init(
        timer1.timer0,
        esp_hal::rng::Rng::new(rng),
        clk,
    )
    .unwrap();
    let connector = BleConnector::new(&init, bluetooth);
    let controller: ExternalController<_, 20> = ExternalController::new(connector);
    run(controller).await;
}


async fn get_sonar(
    trig_pin: &mut Output<'_>, 
    echo_pin: &mut Input<'_>, 
    delay: &mut Delay, 
    rtc: &mut Rtc<'_>,
    sound_velocity: f64) -> f64 {
    trig_pin.set_high();
    delay.delay_micros(10);
    trig_pin.set_low();
    echo_pin.wait_for_high().await;
    // loop {
    //     if echo_pin.is_high() {
    //         break;
    //     }
    // };
    let start = rtc.current_time();
    echo_pin.wait_for_low().await;
    // loop {
    //     if echo_pin.is_low() {
    //         break;
    //     }
    // }
    let end = rtc.current_time();
    let ping_time = (end - start).num_microseconds().unwrap() as f64;
    let distance = ping_time*sound_velocity / 2.0 / 10000.0;
    return distance;
    

}