use esp_hal::aes::Aes;

use crate::ecrypt::decryption_for_connect;

pub const ENCRYPTION_KEY: [u8; 16] = [3, 109, 87, 69, 7, 100, 107, 82, 79, 82, 112, 100, 7, 81, 0, 3];

pub const ENCRYPTION_KEY_PRICE: [u8; 16] = [121, 1, 87, 110, 101, 118, 0, 107, 107, 65, 7, 86, 114, 98, 71, 65];

pub const ENCRYPTED_DEVICE_UUID: [u8; 52] = [94, 187, 183, 118, 114, 78, 165, 255, 235, 
240, 193, 125, 142, 163, 20, 45, 158, 201, 90, 72, 30, 179, 250, 109, 197, 100, 161, 62, 85, 55, 122, 32, 30, 
121, 152, 44, 155, 28, 153, 135, 248, 189, 243, 198, 179, 152, 31, 39, 129, 119, 93, 152];

pub const ENCRYPTION_DEVICE_ID_KEY: [u8; 16] = [122, 80, 122, 105, 115, 78, 53, 55, 122, 102, 72, 119, 119, 103, 50, 76];
pub const DEVICE_ID: [u8; 16] = [120, 88, 72, 53, 114, 54, 52, 88, 116, 48, 119, 120, 117, 72, 78, 88];

pub const ENCRYPTION_CONNECT_MSG: [u8; 9] = *b"ozxlerfor";

/// Size of L2CAP packets (ATT MTU is this - 4)
/// 
/// Size of L2CAP packets
#[cfg(not(feature = "esp"))]
pub const L2CAP_MTU: usize = 251;
#[cfg(feature = "esp")]
// Some esp chips only accept an MTU >= 1017
pub const L2CAP_MTU: usize = 1017;

pub const XFPO: [u8; 16] = [109, 97, 120, 104, 111, 105, 115, 114, 106, 108, 102, 97, 121, 119, 107, 121];
pub const XFUG: [u8; 16] = [97, 107, 116, 112, 112, 114, 98, 120, 98, 111, 122, 107, 109, 99, 99, 102];
pub const XVU2: [u8; 16] = [115, 111, 99, 111, 98, 107, 114, 110, 121, 116, 108, 120, 118, 106, 102, 97];
pub const XIU0: [u8; 16] = [114, 114, 98, 118, 109, 99, 104, 118, 114, 118, 98, 109, 110, 109, 98, 116];
pub const XMU3: [u8; 16] = [122, 101, 119, 118, 109, 107, 116, 122, 99, 119, 122, 105, 98, 109, 113, 105];


pub fn contain_pockets(aes: &mut Aes<'_>, data: &[u8]) -> bool {
    let pockets = [XFPO, XFUG, XVU2, XMU3, XIU0];
    for p in pockets {
        if p == data {
            return true;
        }
    }
    let mut new_data: [u8; 16] = [0; 16];
    for d in data.iter().enumerate() {
        new_data[d.0] = *d.1;
    }
    if decryption_for_connect(aes, &mut new_data)[4..13] == ENCRYPTION_CONNECT_MSG {
        return true;
    }
    return false;
}