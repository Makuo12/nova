use esp_hal::aes::{Aes, Mode};
use esp_println::println;
use log::info;

use crate::{constant::{ENCRYPTION_CONNECT_MSG, ENCRYPTION_DEVICE_ID_KEY, ENCRYPTION_KEY, ENCRYPTION_KEY_PRICE}, modify_connect_success, state::{MutexBool, ReadState}};


pub fn decryption_for_connect<'a>(aes: &mut Aes<'_>, ciphertext: &'a mut [u8; 16]) -> &'a[u8; 16] {
    aes.process(ciphertext, Mode::Decryption128, ENCRYPTION_KEY);
    info!("deciphertext: {:?}", ciphertext.map(|c| c as char)); 
    return ciphertext;
}

pub fn aes_cipher<'a>(aes: &mut Aes<'_>, plaintext: &'a mut [u8; 16], state: &ReadState) -> &'a[u8; 16] {
    match state {
        ReadState::Price => {
            aes.process(plaintext, Mode::Encryption128, ENCRYPTION_KEY_PRICE);
            return plaintext;
        },
        ReadState::Secret => {
            aes.process(plaintext, Mode::Encryption128, ENCRYPTION_DEVICE_ID_KEY);
        },
        _ => {}
    }
    return plaintext;
}

pub async fn confirm(plaintext: &[u8; 16], connection_success: &'static MutexBool) {
    if ENCRYPTION_CONNECT_MSG == plaintext[4..13] {
        modify_connect_success(true, connection_success).await;
        println!("compare successfull");
    }
}