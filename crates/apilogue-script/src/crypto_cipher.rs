//! CryptoJS AES / TripleDES compatibility helpers for the script sandbox.
//!
//! Pure-Rust AES (via the `aes` crate) and a small DES / 3DES implementation
//! plus CBC / ECB / CFB / OFB / CTR modes, PKCS#7 / zero / no padding and the
//! OpenSSL `EVP_BytesToKey` (MD5) KDF used by CryptoJS passphrase mode.

use aes::cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use md5::{Digest as _, Md5};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
struct CipherRequest {
    op: String,
    algorithm: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    padding: String,
    #[serde(default)]
    passphrase: Option<String>,
    #[serde(default)]
    key_hex: Option<String>,
    #[serde(default)]
    iv_hex: Option<String>,
    #[serde(default)]
    salt_hex: Option<String>,
    #[serde(default, rename = "drop")]
    drop_words: Option<u32>,
    data_hex: String,
}

fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
    let trimmed = hex.trim();
    if trimmed.len() % 2 != 0 {
        return Err("十六进制数据长度必须为偶数".into());
    }
    let mut out = Vec::with_capacity(trimmed.len() / 2);
    let bytes = trimmed.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let parse = |b: u8| match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        };
        match (parse(pair[0]), parse(pair[1])) {
            (Some(hi), Some(lo)) => out.push(hi * 16 + lo),
            _ => return Err("十六进制数据包含非法字符".into()),
        }
    }
    Ok(out)
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

// ----------------------------- DES / 3DES -----------------------------

const IP: [u8; 64] = [
    58, 50, 42, 34, 26, 18, 10, 2, 60, 52, 44, 36, 28, 20, 12, 4, 62, 54, 46, 38, 30, 22, 14, 6,
    64, 56, 48, 40, 32, 24, 16, 8, 57, 49, 41, 33, 25, 17, 9, 1, 59, 51, 43, 35, 27, 19, 11, 3,
    61, 53, 45, 37, 29, 21, 13, 5, 63, 55, 47, 39, 31, 23, 15, 7,
];
const FP: [u8; 64] = [
    40, 8, 48, 16, 56, 24, 64, 32, 39, 7, 47, 15, 55, 23, 63, 31, 38, 6, 46, 14, 54, 22, 62, 30,
    37, 5, 45, 13, 53, 21, 61, 29, 36, 4, 44, 12, 52, 20, 60, 28, 35, 3, 43, 11, 51, 19, 59, 27,
    34, 2, 42, 10, 50, 18, 58, 26, 33, 1, 41, 9, 49, 17, 57, 25,
];
const E_TABLE: [u8; 48] = [
    32, 1, 2, 3, 4, 5, 4, 5, 6, 7, 8, 9, 8, 9, 10, 11, 12, 13, 12, 13, 14, 15, 16, 17, 16, 17,
    18, 19, 20, 21, 20, 21, 22, 23, 24, 25, 24, 25, 26, 27, 28, 29, 28, 29, 30, 31, 32, 1,
];
const P_TABLE: [u8; 32] = [
    16, 7, 20, 21, 29, 12, 28, 17, 1, 15, 23, 26, 5, 18, 31, 10, 2, 8, 24, 14, 32, 27, 3, 9, 19,
    13, 30, 6, 22, 11, 4, 25,
];
const PC1: [u8; 56] = [
    57, 49, 41, 33, 25, 17, 9, 1, 58, 50, 42, 34, 26, 18, 10, 2, 59, 51, 43, 35, 27, 19, 11, 3,
    60, 52, 44, 36, 63, 55, 47, 39, 31, 23, 15, 7, 62, 54, 46, 38, 30, 22, 14, 6, 61, 53, 45, 37,
    29, 21, 13, 5, 28, 20, 12, 4,
];
const PC2: [u8; 48] = [
    14, 17, 11, 24, 1, 5, 3, 28, 15, 6, 21, 10, 23, 19, 12, 4, 26, 8, 16, 7, 27, 20, 13, 2, 41,
    52, 31, 37, 47, 55, 30, 40, 51, 45, 33, 48, 44, 49, 39, 56, 34, 53, 46, 42, 50, 36, 29, 32,
];
const SHIFTS: [u32; 16] = [1, 1, 2, 2, 2, 2, 2, 2, 1, 2, 2, 2, 2, 2, 2, 1];
const SBOX: [[u8; 64]; 8] = [
    [
        14, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7, 0, 15, 7, 4, 14, 2, 13, 1, 10, 6,
        12, 11, 9, 5, 3, 8, 4, 1, 14, 8, 13, 6, 2, 11, 15, 12, 9, 7, 3, 10, 5, 0, 15, 12, 8, 2,
        4, 9, 1, 7, 5, 11, 3, 14, 10, 0, 6, 13,
    ],
    [
        15, 1, 8, 14, 6, 11, 3, 4, 9, 7, 2, 13, 12, 0, 5, 10, 3, 13, 4, 7, 15, 2, 8, 14, 12, 0,
        1, 10, 6, 9, 11, 5, 0, 14, 7, 11, 10, 4, 13, 1, 5, 8, 12, 6, 9, 3, 2, 15, 13, 8, 10, 1,
        3, 15, 4, 2, 11, 6, 7, 12, 0, 5, 14, 9,
    ],
    [
        10, 0, 9, 14, 6, 3, 15, 5, 1, 13, 12, 7, 11, 4, 2, 8, 13, 7, 0, 9, 3, 4, 6, 10, 2, 8, 5,
        14, 12, 11, 15, 1, 13, 6, 4, 9, 8, 15, 3, 0, 11, 1, 2, 12, 5, 10, 14, 7, 1, 10, 13, 0, 6,
        9, 8, 7, 4, 15, 14, 3, 11, 5, 2, 12,
    ],
    [
        7, 13, 14, 3, 0, 6, 9, 10, 1, 2, 8, 5, 11, 12, 4, 15, 13, 8, 11, 5, 6, 15, 0, 3, 4, 7,
        2, 12, 1, 10, 14, 9, 10, 6, 9, 0, 12, 11, 7, 13, 15, 1, 3, 14, 5, 2, 8, 4, 3, 15, 0, 6,
        10, 1, 13, 8, 9, 4, 5, 11, 12, 7, 2, 14,
    ],
    [
        2, 12, 4, 1, 7, 10, 11, 6, 8, 5, 3, 15, 13, 0, 14, 9, 14, 11, 2, 12, 4, 7, 13, 1, 5, 0,
        15, 10, 3, 9, 8, 6, 4, 2, 1, 11, 10, 13, 7, 8, 15, 9, 12, 5, 6, 3, 0, 14, 11, 8, 12, 7,
        1, 14, 2, 13, 6, 15, 0, 9, 10, 4, 5, 3,
    ],
    [
        12, 1, 10, 15, 9, 2, 6, 8, 0, 13, 3, 4, 14, 7, 5, 11, 10, 15, 4, 2, 7, 12, 9, 5, 6, 1, 13,
        14, 0, 11, 3, 8, 9, 14, 15, 5, 2, 8, 12, 3, 7, 0, 4, 10, 1, 13, 11, 6, 4, 3, 2, 12, 9, 5,
        15, 10, 11, 14, 1, 7, 6, 0, 8, 13,
    ],
    [
        4, 11, 2, 14, 15, 0, 8, 13, 3, 12, 9, 7, 5, 10, 6, 1, 13, 0, 11, 7, 4, 9, 1, 10, 14, 3,
        5, 12, 2, 15, 8, 6, 1, 4, 11, 13, 12, 3, 7, 14, 10, 15, 6, 8, 0, 5, 9, 2, 6, 11, 13, 8, 1,
        4, 10, 7, 9, 5, 0, 15, 14, 2, 3, 12,
    ],
    [
        13, 2, 8, 4, 6, 15, 11, 1, 10, 9, 3, 14, 5, 0, 12, 7, 1, 15, 13, 8, 10, 3, 7, 4, 12, 5, 6,
        11, 0, 14, 9, 2, 7, 11, 4, 1, 9, 12, 14, 2, 0, 6, 10, 13, 15, 3, 5, 8, 2, 1, 14, 7, 4, 10,
        8, 13, 15, 12, 9, 0, 3, 5, 6, 11,
    ],
];

fn permute(input: u64, input_bits: usize, table: &[u8]) -> u64 {
    let mut out = 0u64;
    for &pos in table {
        out = (out << 1) | ((input >> (input_bits - pos as usize)) & 1);
    }
    out
}

fn des_subkeys(key: &[u8]) -> [u64; 16] {
    let mut key_u64 = 0u64;
    for &b in key.iter().take(8) {
        key_u64 = (key_u64 << 8) | b as u64;
    }
    let key56 = permute(key_u64, 64, &PC1);
    let mut c = ((key56 >> 28) & 0x0fff_ffff) as u32;
    let mut d = (key56 & 0x0fff_ffff) as u32;
    let mut subkeys = [0u64; 16];
    for (round, &shift) in SHIFTS.iter().enumerate() {
        c = ((c << shift) | (c >> (28 - shift))) & 0x0fff_ffff;
        d = ((d << shift) | (d >> (28 - shift))) & 0x0fff_ffff;
        let cd = ((c as u64) << 28) | d as u64;
        subkeys[round] = permute(cd, 56, &PC2);
    }
    subkeys
}

fn des_block(subkeys: &[u64; 16], block: [u8; 8], decrypt: bool) -> [u8; 8] {
    let input = u64::from_be_bytes(block);
    let ip = permute(input, 64, &IP);
    let mut left = (ip >> 32) as u32;
    let mut right = ip as u32;
    for round in 0..16 {
        let subkey = subkeys[if decrypt { 15 - round } else { round }];
        let expanded = permute(right as u64, 32, &E_TABLE) ^ subkey;
        let mut s_out = 0u32;
        for i in 0..8 {
            let chunk = ((expanded >> (42 - 6 * i)) & 0x3f) as usize;
            let row = ((chunk & 0x20) >> 4) | (chunk & 1);
            let col = (chunk >> 1) & 0x0f;
            s_out = (s_out << 4) | SBOX[i][row * 16 + col] as u32;
        }
        let f = permute(s_out as u64, 32, &P_TABLE) as u32;
        let next = left ^ f;
        left = right;
        right = next;
    }
    let preoutput = ((right as u64) << 32) | left as u64;
    permute(preoutput, 64, &FP).to_be_bytes()
}

enum BlockCipher {
    Aes128(aes::Aes128),
    Aes192(aes::Aes192),
    Aes256(aes::Aes256),
    TripleDes([u64; 16], [u64; 16], [u64; 16]),
    Des([u64; 16]),
    Blowfish(blowfish::Blowfish),
}

impl BlockCipher {
    fn block_size(&self) -> usize {
        match self {
            BlockCipher::TripleDes(..) | BlockCipher::Des(_) | BlockCipher::Blowfish(_) => 8,
            _ => 16,
        }
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        match self {
            BlockCipher::Aes128(cipher) => {
                let mut b = Array::from(<[u8; 16]>::try_from(&block[..]).unwrap());
                cipher.encrypt_block(&mut b);
                block.copy_from_slice(&b);
            }
            BlockCipher::Aes192(cipher) => {
                let mut b = Array::from(<[u8; 16]>::try_from(&block[..]).unwrap());
                cipher.encrypt_block(&mut b);
                block.copy_from_slice(&b);
            }
            BlockCipher::Aes256(cipher) => {
                let mut b = Array::from(<[u8; 16]>::try_from(&block[..]).unwrap());
                cipher.encrypt_block(&mut b);
                block.copy_from_slice(&b);
            }
            BlockCipher::TripleDes(k1, k2, k3) => {
                let mut b = <[u8; 8]>::try_from(&block[..]).unwrap();
                b = des_block(k1, b, false);
                b = des_block(k2, b, true);
                b = des_block(k3, b, false);
                block.copy_from_slice(&b);
            }
            BlockCipher::Des(subkeys) => {
                let b = <[u8; 8]>::try_from(&block[..]).unwrap();
                block.copy_from_slice(&des_block(subkeys, b, false));
            }
            BlockCipher::Blowfish(cipher) => {
                let mut b = Array::from(<[u8; 8]>::try_from(&block[..]).unwrap());
                cipher.encrypt_block(&mut b);
                block.copy_from_slice(&b);
            }
        }
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        match self {
            BlockCipher::Aes128(cipher) => {
                let mut b = Array::from(<[u8; 16]>::try_from(&block[..]).unwrap());
                cipher.decrypt_block(&mut b);
                block.copy_from_slice(&b);
            }
            BlockCipher::Aes192(cipher) => {
                let mut b = Array::from(<[u8; 16]>::try_from(&block[..]).unwrap());
                cipher.decrypt_block(&mut b);
                block.copy_from_slice(&b);
            }
            BlockCipher::Aes256(cipher) => {
                let mut b = Array::from(<[u8; 16]>::try_from(&block[..]).unwrap());
                cipher.decrypt_block(&mut b);
                block.copy_from_slice(&b);
            }
            BlockCipher::TripleDes(k1, k2, k3) => {
                let mut b = <[u8; 8]>::try_from(&block[..]).unwrap();
                b = des_block(k3, b, true);
                b = des_block(k2, b, false);
                b = des_block(k1, b, true);
                block.copy_from_slice(&b);
            }
            BlockCipher::Des(subkeys) => {
                let b = <[u8; 8]>::try_from(&block[..]).unwrap();
                block.copy_from_slice(&des_block(subkeys, b, true));
            }
            BlockCipher::Blowfish(cipher) => {
                let mut b = Array::from(<[u8; 8]>::try_from(&block[..]).unwrap());
                cipher.decrypt_block(&mut b);
                block.copy_from_slice(&b);
            }
        }
    }
}

fn build_cipher(algorithm: &str, key: &[u8]) -> Result<BlockCipher, String> {
    match algorithm.to_ascii_uppercase().as_str() {
        "AES" | "AES128" | "AES192" | "AES256" => match key.len() {
            16 => {
                let key_arr = Array::from(<[u8; 16]>::try_from(key).unwrap());
                Ok(BlockCipher::Aes128(aes::Aes128::new(&key_arr)))
            }
            24 => {
                let key_arr = Array::from(<[u8; 24]>::try_from(key).unwrap());
                Ok(BlockCipher::Aes192(aes::Aes192::new(&key_arr)))
            }
            32 => {
                let key_arr = Array::from(<[u8; 32]>::try_from(key).unwrap());
                Ok(BlockCipher::Aes256(aes::Aes256::new(&key_arr)))
            }
            other => Err(format!(
                "AES 密钥长度必须为 16 / 24 / 32 字节（实际 {other} 字节）"
            )),
        },
        "TRIPLEDES" | "DES-EDE3" | "3DES" => {
            let mut k = [0u8; 24];
            match key.len() {
                24 => k.copy_from_slice(key),
                16 => {
                    k[..16].copy_from_slice(key);
                    k[16..].copy_from_slice(&key[..8]);
                }
                8 => {
                    k[..8].copy_from_slice(key);
                    k[8..16].copy_from_slice(key);
                    k[16..].copy_from_slice(key);
                }
                other => {
                    return Err(format!(
                        "TripleDES 密钥长度必须为 24（或 16 / 8）字节（实际 {other} 字节）"
                    ));
                }
            }
            Ok(BlockCipher::TripleDes(
                des_subkeys(&k[..8]),
                des_subkeys(&k[8..16]),
                des_subkeys(&k[16..24]),
            ))
        }
        "DES" => {
            if key.len() != 8 {
                return Err(format!(
                    "DES 密钥长度必须为 8 字节（实际 {} 字节）",
                    key.len()
                ));
            }
            Ok(BlockCipher::Des(des_subkeys(key)))
        }
        "BLOWFISH" => {
            if key.len() < 4 || key.len() > 56 {
                return Err(format!(
                    "Blowfish 密钥长度必须为 4–56 字节（实际 {} 字节）",
                    key.len()
                ));
            }
            let cipher = blowfish::Blowfish::new_from_slice(key)
                .map_err(|_| "Blowfish 密钥初始化失败".to_string())?;
            Ok(BlockCipher::Blowfish(cipher))
        }
        other => Err(format!("不支持的 CryptoJS 算法 `{other}`")),
    }
}

fn evp_bytes_to_key(
    passphrase: &[u8],
    salt: &[u8],
    key_len: usize,
    iv_len: usize,
) -> (Vec<u8>, Vec<u8>) {
    let mut derived = Vec::with_capacity(key_len + iv_len);
    let mut prev: Vec<u8> = Vec::new();
    while derived.len() < key_len + iv_len {
        let mut hasher = Md5::new();
        hasher.update(&prev);
        hasher.update(passphrase);
        hasher.update(salt);
        let digest = hasher.finalize().to_vec();
        derived.extend_from_slice(&digest);
        prev = digest;
    }
    (
        derived[..key_len].to_vec(),
        derived[key_len..key_len + iv_len].to_vec(),
    )
}

fn pad_data(data: &[u8], block_size: usize, padding: &str) -> Result<Vec<u8>, String> {
    match padding.to_ascii_lowercase().as_str() {
        "pkcs7" | "" => {
            let pad = block_size - (data.len() % block_size);
            let mut out = data.to_vec();
            out.extend(std::iter::repeat(pad as u8).take(pad));
            Ok(out)
        }
        "nopadding" => {
            if data.len() % block_size != 0 {
                return Err(format!(
                    "NoPadding 数据长度必须是块大小 {block_size} 的整数倍"
                ));
            }
            Ok(data.to_vec())
        }
        "zeropadding" => {
            let rem = data.len() % block_size;
            let mut out = data.to_vec();
            if rem != 0 {
                out.extend(std::iter::repeat(0u8).take(block_size - rem));
            }
            Ok(out)
        }
        other => Err(format!("不支持的 CryptoJS 填充方式 `{other}`")),
    }
}

fn unpad_data(data: &[u8], block_size: usize, padding: &str) -> Result<Vec<u8>, String> {
    match padding.to_ascii_lowercase().as_str() {
        "pkcs7" | "" => {
            let Some(&last) = data.last() else {
                return Err("Pkcs7 填充数据为空".into());
            };
            let pad = last as usize;
            if pad == 0 || pad > block_size || pad > data.len() {
                return Err("Pkcs7 填充无效（密钥或 IV 错误？）".into());
            }
            if !data[data.len() - pad..].iter().all(|&b| b == last) {
                return Err("Pkcs7 填充无效（密钥或 IV 错误？）".into());
            }
            Ok(data[..data.len() - pad].to_vec())
        }
        "nopadding" => Ok(data.to_vec()),
        "zeropadding" => {
            let mut end = data.len();
            while end > 0 && data[end - 1] == 0 {
                end -= 1;
            }
            Ok(data[..end].to_vec())
        }
        other => Err(format!("不支持的 CryptoJS 填充方式 `{other}`")),
    }
}

fn increment_counter(counter: &mut [u8]) {
    for byte in counter.iter_mut().rev() {
        *byte = byte.wrapping_add(1);
        if *byte != 0 {
            break;
        }
    }
}

fn process_blocks(
    cipher: &BlockCipher,
    mode: &str,
    encrypt: bool,
    iv: &[u8],
    data: &[u8],
) -> Result<Vec<u8>, String> {
    let block_size = cipher.block_size();
    if !matches!(mode, "ECB" | "CBC" | "CFB" | "OFB" | "CTR") {
        return Err(format!("不支持的 CryptoJS 模式 `{mode}`"));
    }
    if mode != "ECB" && iv.len() != block_size {
        return Err(format!(
            "{mode} 模式 IV 长度必须为 {block_size} 字节（实际 {} 字节）",
            iv.len()
        ));
    }
    if data.len() % block_size != 0 {
        return Err(format!("数据长度必须是块大小 {block_size} 的整数倍"));
    }
    let mut out = Vec::with_capacity(data.len());
    match mode {
        "ECB" => {
            for chunk in data.chunks_exact(block_size) {
                let mut block = chunk.to_vec();
                if encrypt {
                    cipher.encrypt_block(&mut block);
                } else {
                    cipher.decrypt_block(&mut block);
                }
                out.extend_from_slice(&block);
            }
        }
        "CBC" => {
            let mut prev = iv.to_vec();
            for chunk in data.chunks_exact(block_size) {
                let mut block = chunk.to_vec();
                if encrypt {
                    for (b, p) in block.iter_mut().zip(prev.iter()) {
                        *b ^= *p;
                    }
                    cipher.encrypt_block(&mut block);
                    prev = block.clone();
                } else {
                    let cipher_block = block.clone();
                    cipher.decrypt_block(&mut block);
                    for (b, p) in block.iter_mut().zip(prev.iter()) {
                        *b ^= *p;
                    }
                    prev = cipher_block;
                }
                out.extend_from_slice(&block);
            }
        }
        "CFB" => {
            let mut prev = iv.to_vec();
            for chunk in data.chunks_exact(block_size) {
                let mut keystream = prev.clone();
                cipher.encrypt_block(&mut keystream);
                let mut block: Vec<u8> = chunk
                    .iter()
                    .zip(keystream.iter())
                    .map(|(a, b)| a ^ b)
                    .collect();
                if encrypt {
                    prev = block.clone();
                } else {
                    prev = chunk.to_vec();
                }
                out.append(&mut block);
            }
        }
        "OFB" => {
            let mut feedback = iv.to_vec();
            for chunk in data.chunks_exact(block_size) {
                cipher.encrypt_block(&mut feedback);
                let block: Vec<u8> = chunk
                    .iter()
                    .zip(feedback.iter())
                    .map(|(a, b)| a ^ b)
                    .collect();
                out.extend_from_slice(&block);
            }
        }
        "CTR" => {
            let mut counter = iv.to_vec();
            for chunk in data.chunks_exact(block_size) {
                let mut keystream = counter.clone();
                cipher.encrypt_block(&mut keystream);
                let block: Vec<u8> = chunk
                    .iter()
                    .zip(keystream.iter())
                    .map(|(a, b)| a ^ b)
                    .collect();
                out.extend_from_slice(&block);
                increment_counter(&mut counter);
            }
        }
        _ => unreachable!(),
    }
    Ok(out)
}

fn rc4_apply(key: &[u8], data: &[u8], drop_bytes: usize) -> Vec<u8> {
    let mut s = [0u8; 256];
    for (index, value) in s.iter_mut().enumerate() {
        *value = index as u8;
    }
    let mut j = 0u8;
    for index in 0..256usize {
        j = j
            .wrapping_add(s[index])
            .wrapping_add(key[index % key.len()]);
        s.swap(index, j as usize);
    }
    let mut i = 0u8;
    let mut j = 0u8;
    let mut next_byte = || {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[i as usize]);
        s.swap(i as usize, j as usize);
        s[(s[i as usize].wrapping_add(s[j as usize])) as usize]
    };
    for _ in 0..drop_bytes {
        let _ = next_byte();
    }
    data.iter().map(|&byte| byte ^ next_byte()).collect()
}

const RABBIT_A: [u32; 8] = [
    0x4D34D34D, 0xD34D34D3, 0x34D34D34, 0x4D34D34D, 0xD34D34D3, 0x34D34D34, 0x4D34D34D,
    0xD34D34D3,
];

struct RabbitState {
    x: [u32; 8],
    c: [u32; 8],
    carry: u32,
}

impl RabbitState {
    fn new(key: &[u8], legacy: bool) -> Result<Self, String> {
        if key.len() != 16 {
            return Err(format!(
                "Rabbit 密钥长度必须为 16 字节（实际 {} 字节）",
                key.len()
            ));
        }
        let mut k = [0u32; 4];
        for (index, word) in k.iter_mut().enumerate() {
            let start = index * 4;
            let raw = u32::from_be_bytes([
                key[start],
                key[start + 1],
                key[start + 2],
                key[start + 3],
            ]);
            *word = if legacy { raw } else { raw.swap_bytes() };
        }
        let x = [
            k[0],
            (k[3] << 16) | (k[2] >> 16),
            k[1],
            (k[0] << 16) | (k[3] >> 16),
            k[2],
            (k[1] << 16) | (k[0] >> 16),
            k[3],
            (k[2] << 16) | (k[1] >> 16),
        ];
        let c = [
            (k[2] << 16) | (k[2] >> 16),
            (k[0] & 0xffff_0000) | (k[1] & 0x0000_ffff),
            (k[3] << 16) | (k[3] >> 16),
            (k[1] & 0xffff_0000) | (k[2] & 0x0000_ffff),
            (k[0] << 16) | (k[0] >> 16),
            (k[2] & 0xffff_0000) | (k[3] & 0x0000_ffff),
            (k[1] << 16) | (k[1] >> 16),
            (k[3] & 0xffff_0000) | (k[0] & 0x0000_ffff),
        ];
        let mut state = Self { x, c, carry: 0 };
        for _ in 0..4 {
            state.counter_update();
            state.next_state();
        }
        for j in 0..8 {
            state.c[j] ^= state.x[(j + 4) % 8];
        }
        Ok(state)
    }

    fn iv_setup(&mut self, iv: &[u8]) -> Result<(), String> {
        if iv.len() != 8 {
            return Err(format!(
                "Rabbit IV 长度必须为 8 字节（实际 {} 字节）",
                iv.len()
            ));
        }
        // CryptoJS treats IV words as big-endian then byte-swaps each word.
        let iv0 = u32::from_le_bytes([iv[0], iv[1], iv[2], iv[3]]);
        let iv1 = u32::from_le_bytes([iv[4], iv[5], iv[6], iv[7]]);
        let i0 = iv0;
        let i2 = iv1;
        let i1 = (i0 >> 16) | (i2 & 0xffff_0000);
        let i3 = (i2 << 16) | (i0 & 0x0000_ffff);
        self.c[0] ^= i0;
        self.c[1] ^= i1;
        self.c[2] ^= i2;
        self.c[3] ^= i3;
        self.c[4] ^= i0;
        self.c[5] ^= i1;
        self.c[6] ^= i2;
        self.c[7] ^= i3;
        for _ in 0..4 {
            self.counter_update();
            self.next_state();
        }
        Ok(())
    }

    fn counter_update(&mut self) {
        let mut carry = self.carry as u64;
        for j in 0..8 {
            let sum = self.c[j] as u64 + RABBIT_A[j] as u64 + carry;
            self.c[j] = sum as u32;
            carry = sum >> 32;
        }
        self.carry = carry as u32;
    }

    fn next_state(&mut self) {
        let mut g = [0u32; 8];
        for j in 0..8 {
            let sum = self.x[j].wrapping_add(self.c[j]) as u64;
            let square = sum.wrapping_mul(sum);
            g[j] = (square as u32) ^ ((square >> 32) as u32);
        }
        self.x[0] = g[0]
            .wrapping_add(g[7].rotate_left(16))
            .wrapping_add(g[6].rotate_left(16));
        self.x[1] = g[1]
            .wrapping_add(g[0].rotate_left(8))
            .wrapping_add(g[7]);
        self.x[2] = g[2]
            .wrapping_add(g[1].rotate_left(16))
            .wrapping_add(g[0].rotate_left(16));
        self.x[3] = g[3]
            .wrapping_add(g[2].rotate_left(8))
            .wrapping_add(g[1]);
        self.x[4] = g[4]
            .wrapping_add(g[3].rotate_left(16))
            .wrapping_add(g[2].rotate_left(16));
        self.x[5] = g[5]
            .wrapping_add(g[4].rotate_left(8))
            .wrapping_add(g[3]);
        self.x[6] = g[6]
            .wrapping_add(g[5].rotate_left(16))
            .wrapping_add(g[4].rotate_left(16));
        self.x[7] = g[7]
            .wrapping_add(g[6].rotate_left(8))
            .wrapping_add(g[5]);
    }

    fn next_block(&mut self) -> [u8; 16] {
        self.counter_update();
        self.next_state();
        let x = &self.x;
        let s0 = ((x[0] & 0xffff) ^ (x[5] >> 16))
            | (((x[0] >> 16) ^ (x[3] & 0xffff)) << 16);
        let s1 = ((x[2] & 0xffff) ^ (x[7] >> 16))
            | (((x[2] >> 16) ^ (x[5] & 0xffff)) << 16);
        let s2 = ((x[4] & 0xffff) ^ (x[1] >> 16))
            | (((x[4] >> 16) ^ (x[7] & 0xffff)) << 16);
        let s3 = ((x[6] & 0xffff) ^ (x[3] >> 16))
            | (((x[6] >> 16) ^ (x[1] & 0xffff)) << 16);
        let mut out = [0u8; 16];
        out[0..4].copy_from_slice(&s0.to_le_bytes());
        out[4..8].copy_from_slice(&s1.to_le_bytes());
        out[8..12].copy_from_slice(&s2.to_le_bytes());
        out[12..16].copy_from_slice(&s3.to_le_bytes());
        out
    }
}

fn rabbit_apply(
    key: &[u8],
    iv: Option<&[u8]>,
    data: &[u8],
    legacy: bool,
) -> Result<Vec<u8>, String> {
    let mut state = RabbitState::new(key, legacy)?;
    if let Some(iv) = iv {
        if !iv.is_empty() {
            state.iv_setup(iv)?;
        }
    }
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(16) {
        let block = state.next_block();
        for (index, byte) in chunk.iter().enumerate() {
            out.push(byte ^ block[index]);
        }
    }
    Ok(out)
}

fn cipher_impl(request_json: &str) -> Result<String, String> {
    let request: CipherRequest = serde_json::from_str(request_json)
        .map_err(|err| format!("CryptoJS 参数无效：{err}"))?;
    let encrypt = match request.op.as_str() {
        "encrypt" => true,
        "decrypt" => false,
        other => return Err(format!("未知操作 `{other}`")),
    };
    let algorithm_upper = request.algorithm.to_ascii_uppercase();
    let is_aes = matches!(
        algorithm_upper.as_str(),
        "AES" | "AES128" | "AES192" | "AES256"
    );
    let is_rc4 = matches!(algorithm_upper.as_str(), "RC4" | "RC4DROP");
    let is_rabbit = matches!(algorithm_upper.as_str(), "RABBIT" | "RABBITLEGACY");
    let is_rabbit_legacy = algorithm_upper == "RABBITLEGACY";
    let is_des = algorithm_upper == "DES";
    let is_blowfish = algorithm_upper == "BLOWFISH";
    let algorithm = if is_aes {
        "AES".to_string()
    } else if algorithm_upper == "TRIPLEDES" {
        "TripleDES".to_string()
    } else if is_des {
        "DES".to_string()
    } else if is_blowfish {
        "Blowfish".to_string()
    } else if is_rc4 {
        algorithm_upper.clone()
    } else if is_rabbit {
        if is_rabbit_legacy {
            "RabbitLegacy".to_string()
        } else {
            "Rabbit".to_string()
        }
    } else {
        return Err(format!("不支持的 CryptoJS 算法 `{}`", request.algorithm));
    };
    let mode = if request.mode.trim().is_empty() {
        "CBC".to_string()
    } else {
        request.mode.trim().to_ascii_uppercase()
    };
    let padding = if request.padding.trim().is_empty() {
        "Pkcs7".to_string()
    } else {
        request.padding.trim().to_string()
    };
    let (key, iv) = if let Some(passphrase) = request.passphrase.as_deref() {
        let salt = match request.salt_hex.as_deref() {
            Some(salt) => hex_to_bytes(salt)?,
            None if encrypt => {
                return Err("缺少 CryptoJS 加密 salt".into());
            }
            None => return Err("CryptoJS 解密缺少 salt（无法派生密钥）".into()),
        };
        let (key_len, iv_len) = if is_aes {
            (32, 16)
        } else if is_rc4 {
            (32, 0)
        } else if is_rabbit {
            (16, 8)
        } else if is_des {
            (8, 8)
        } else if is_blowfish {
            (16, 8)
        } else {
            (24, 8)
        };
        evp_bytes_to_key(passphrase.as_bytes(), &salt, key_len, iv_len)
    } else {
        let key_hex = request
            .key_hex
            .as_deref()
            .ok_or_else(|| "缺少 CryptoJS 密钥".to_string())?;
        let key = hex_to_bytes(key_hex)?;
        let iv = match request.iv_hex.as_deref() {
            Some(iv) if !iv.is_empty() => hex_to_bytes(iv)?,
            _ => Vec::new(),
        };
        (key, iv)
    };
    let data = hex_to_bytes(&request.data_hex)?;
    if is_rc4 {
        if key.is_empty() {
            return Err("RC4 密钥不能为空".into());
        }
        let drop_words = if algorithm_upper == "RC4DROP" {
            request.drop_words.unwrap_or(192)
        } else {
            0
        };
        if drop_words > 1_000_000 {
            return Err("RC4 drop 过大".into());
        }
        let drop_bytes = (drop_words as usize).saturating_mul(4);
        let output = rc4_apply(&key, &data, drop_bytes);
        return Ok(bytes_to_hex(&output));
    }
    if is_rabbit {
        let iv_option = if iv.is_empty() {
            None
        } else {
            Some(iv.as_slice())
        };
        let output = rabbit_apply(&key, iv_option, &data, is_rabbit_legacy)?;
        return Ok(bytes_to_hex(&output));
    }
    let cipher = build_cipher(&algorithm, &key)?;
    let output = if encrypt {
        let padded = pad_data(&data, cipher.block_size(), &padding)?;
        process_blocks(&cipher, &mode, true, &iv, &padded)?
    } else {
        let decrypted = process_blocks(&cipher, &mode, false, &iv, &data)?;
        unpad_data(&decrypted, cipher.block_size(), &padding)?
    };
    Ok(bytes_to_hex(&output))
}

/// Entry point exposed to JavaScript as `__apilogueCipher(requestJson)`.
pub fn native_cipher(request_json: &str) -> String {
    match cipher_impl(request_json) {
        Ok(hex) => json!({ "ok": true, "hex": hex }).to_string(),
        Err(error) => json!({ "ok": false, "error": error }).to_string(),
    }
}

/// Cryptographically random bytes as hex, exposed to JavaScript as
/// `__apilogueRandomHex(len)` for CryptoJS salts / IVs.
pub fn random_hex(len: usize) -> String {
    let len = len.min(1024);
    let mut bytes = vec![0u8; len];
    if getrandom::getrandom(&mut bytes).is_err() {
        let mut state = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ (std::process::id() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for byte in &mut bytes {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state & 0xff) as u8;
        }
    }
    bytes_to_hex(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(op: &str, algorithm: &str, mode: &str, padding: &str, key_hex: &str, iv_hex: &str, data_hex: &str) -> Result<String, String> {
        let req = json!({
            "op": op,
            "algorithm": algorithm,
            "mode": mode,
            "padding": padding,
            "key_hex": key_hex,
            "iv_hex": iv_hex,
            "data_hex": data_hex,
        });
        let response: serde_json::Value =
            serde_json::from_str(&native_cipher(&req.to_string())).unwrap();
        if response["ok"] == true {
            Ok(response["hex"].as_str().unwrap().to_string())
        } else {
            Err(response["error"].as_str().unwrap_or("error").to_string())
        }
    }

    #[test]
    fn aes_cbc_ecb_and_tripledes_match_known_vectors() {
        // NIST AES-128-CBC / ECB vectors.
        assert_eq!(
            call(
                "encrypt",
                "AES",
                "CBC",
                "NoPadding",
                "2b7e151628aed2a6abf7158809cf4f3c",
                "000102030405060708090a0b0c0d0e0f",
                "6bc1bee22e409f96e93d7e117393172a",
            )
            .unwrap(),
            "7649abac8119b246cee98e9b12e9197d"
        );
        assert_eq!(
            call(
                "decrypt",
                "AES",
                "CBC",
                "NoPadding",
                "2b7e151628aed2a6abf7158809cf4f3c",
                "000102030405060708090a0b0c0d0e0f",
                "7649abac8119b246cee98e9b12e9197d",
            )
            .unwrap(),
            "6bc1bee22e409f96e93d7e117393172a"
        );
        assert_eq!(
            call(
                "encrypt",
                "AES",
                "ECB",
                "NoPadding",
                "2b7e151628aed2a6abf7158809cf4f3c",
                "",
                "6bc1bee22e409f96e93d7e117393172a",
            )
            .unwrap(),
            "3ad77bb40d7a3660a89ecaf32466ef97"
        );
        // 3DES CBC (computed with Node crypto des-ede3-cbc, PKCS#7).
        assert_eq!(
            call(
                "encrypt",
                "TripleDES",
                "CBC",
                "Pkcs7",
                "0123456789abcdeffedcba987654321089abcdef01234567",
                "0102030405060708",
                "68656c6c6f20776f726c642033646573",
            )
            .unwrap(),
            "73ac76f8feb4ad514e18fe09339dcbf1488faa6e9cc387d4"
        );
        assert_eq!(
            call(
                "decrypt",
                "TripleDES",
                "CBC",
                "Pkcs7",
                "0123456789abcdeffedcba987654321089abcdef01234567",
                "0102030405060708",
                "73ac76f8feb4ad514e18fe09339dcbf1488faa6e9cc387d4",
            )
            .unwrap(),
            "68656c6c6f20776f726c642033646573"
        );
        // Passphrase KDF roundtrip.
        let encrypted = call_with_passphrase("encrypt", "AES", "68656c6c6f", "secret", "0011223344556677")
            .unwrap();
        let decrypted = call_with_passphrase("decrypt", "AES", &encrypted, "secret", "0011223344556677")
            .unwrap();
        assert_eq!(decrypted, "68656c6c6f");
        // Secure random source for salts / IVs.
        let r1 = random_hex(8);
        let r2 = random_hex(8);
        assert_eq!(r1.len(), 16);
        assert!(r1.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(r1, r2);
        assert_eq!(random_hex(20_000).len(), 2048);
        // RC4 known vectors (Key/Plaintext and Wiki/pedia).
        assert_eq!(
            call(
                "encrypt",
                "RC4",
                "",
                "",
                "4b6579",
                "",
                "506c61696e74657874",
            )
            .unwrap(),
            "bbf316e8d940af0ad3"
        );
        assert_eq!(
            call(
                "decrypt",
                "RC4",
                "",
                "",
                "4b6579",
                "",
                "bbf316e8d940af0ad3",
            )
            .unwrap(),
            "506c61696e74657874"
        );
        assert_eq!(
            call("encrypt", "RC4", "", "", "57696b69", "", "7065646961").unwrap(),
            "1021bf0420"
        );
        // CryptoJS Rabbit / RabbitLegacy official test vectors.
        let zeros = "00".repeat(16);
        assert_eq!(
            call(
                "encrypt",
                "Rabbit",
                "",
                "",
                "00000000000000000000000000000000",
                "",
                &zeros,
            )
            .unwrap(),
            "02f74a1c26456bf5ecd6a536f05457b1"
        );
        assert_eq!(
            call(
                "encrypt",
                "RabbitLegacy",
                "",
                "",
                "00000000000000000000000000000000",
                "",
                &zeros,
            )
            .unwrap(),
            "02f74a1c26456bf5ecd6a536f05457b1"
        );
        assert_eq!(
            call(
                "encrypt",
                "Rabbit",
                "",
                "",
                "c21fcf3881cd5ee8628accb0a9890df8",
                "",
                &zeros,
            )
            .unwrap(),
            "3d02e0c730559112b473b790dee018df"
        );
        assert_eq!(
            call(
                "encrypt",
                "RabbitLegacy",
                "",
                "",
                "dc51c3ac3bfc62f12e3d36fe91281329",
                "",
                &zeros,
            )
            .unwrap(),
            "9c51e28784c37fe9a127f63ec8f32d3d"
        );
        assert_eq!(
            call(
                "encrypt",
                "Rabbit",
                "",
                "",
                "0053a6f94c9ff24598eb3e91e4378add",
                "0d74db42a91077de",
                &zeros,
            )
            .unwrap(),
            "75d186d6bc6905c64f1b2dfdd51f7bfc"
        );
        assert_eq!(
            call(
                "encrypt",
                "RabbitLegacy",
                "",
                "",
                "00000000000000000000000000000000",
                "0000000000000000",
                &zeros,
            )
            .unwrap(),
            "edb70567375dcd7cd89554f85e27a7c6"
        );
        // DES official CryptoJS DES test vectors.
        assert_eq!(
            call(
                "encrypt",
                "DES",
                "ECB",
                "NoPadding",
                "8000000000000000",
                "",
                "0000000000000000",
            )
            .unwrap(),
            "95a8d72813daa94d"
        );
        assert_eq!(
            call(
                "decrypt",
                "DES",
                "ECB",
                "NoPadding",
                "8000000000000000",
                "",
                "95a8d72813daa94d",
            )
            .unwrap(),
            "0000000000000000"
        );
        // Blowfish standard ECB vectors.
        assert_eq!(
            call(
                "encrypt",
                "Blowfish",
                "ECB",
                "NoPadding",
                "0000000000000000",
                "",
                "0000000000000000",
            )
            .unwrap(),
            "4ef997456198dd78"
        );
        assert_eq!(
            call(
                "decrypt",
                "Blowfish",
                "ECB",
                "NoPadding",
                "ffffffffffffffff",
                "",
                "51866fd5b85ecb8a",
            )
            .unwrap(),
            "ffffffffffffffff"
        );
        // Error paths.
        assert!(call("encrypt", "AES", "CBC", "Pkcs7", "00", "", "00").is_err());
        assert!(call("encrypt", "AES", "XXX", "Pkcs7", "00112233445566778899aabbccddeeff", "00112233445566778899aabbccddeeff", "00").is_err());
    }

    fn call_with_passphrase(
        op: &str,
        algorithm: &str,
        data_hex: &str,
        passphrase: &str,
        salt_hex: &str,
    ) -> Result<String, String> {
        // For decrypt input data may be ciphertext hex with no salt prefix; test
        // helper derives key/iv via EVP and calls raw mode logic directly.
        let req = json!({
            "op": op,
            "algorithm": algorithm,
            "mode": "CBC",
            "padding": "Pkcs7",
            "passphrase": passphrase,
            "salt_hex": salt_hex,
            "data_hex": data_hex,
        });
        let response: serde_json::Value =
            serde_json::from_str(&native_cipher(&req.to_string())).unwrap();
        if response["ok"] == true {
            Ok(response["hex"].as_str().unwrap().to_string())
        } else {
            Err(response["error"].as_str().unwrap_or("error").to_string())
        }
    }
}
