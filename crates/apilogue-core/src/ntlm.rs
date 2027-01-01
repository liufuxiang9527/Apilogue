//! REQ-13: NTLMv2 HTTP authentication (`NTLMSSP` Type 1 / Type 2 / Type 3).
//!
//! Pure message builders / parser used by the blocking HTTP transport to
//! perform the `401 NTLM` handshake. Implements MD4 (RFC 1320) + HMAC-MD5
//! internally so no extra crypto dependency is required.

use md5::Digest as _;
use ring::rand::{SecureRandom, SystemRandom};
use std::time::{SystemTime, UNIX_EPOCH};

const SIGNATURE: &[u8; 8] = b"NTLMSSP\0";
const NEGOTIATE_UNICODE: u32 = 0x0000_0001;
const NEGOTIATE_REQUEST_TARGET: u32 = 0x0000_0004;
const NEGOTIATE_NTLM: u32 = 0x0000_0200;
const NEGOTIATE_ALWAYS_SIGN: u32 = 0x0000_8000;
const NEGOTIATE_EXTENDED_SESSIONSECURITY: u32 = 0x0008_0000;
const NEGOTIATE_TARGET_INFO: u32 = 0x0080_0000;
const NEGOTIATE_128: u32 = 0x2000_0000;
const NEGOTIATE_56: u32 = 0x8000_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NtlmCredentials {
    /// Username, optionally prefixed with `DOMAIN\` (or a UPN `user@domain`).
    pub username: String,
    pub password: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NtlmChallenge {
    pub flags: u32,
    pub server_challenge: [u8; 8],
    /// Raw TargetInfo AV pair bytes (may be empty).
    pub target_info: Vec<u8>,
}

/// Split `DOMAIN\user` into `(domain, user)`; plain / UPN usernames keep an
/// empty domain.
pub fn split_ntlm_identity(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if let Some((domain, user)) = trimmed.rsplit_once('\\') {
        (domain.trim().to_string(), user.trim().to_string())
    } else {
        (String::new(), trimmed.to_string())
    }
}

fn utf16le(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

fn md5_bytes(data: &[u8]) -> [u8; 16] {
    let digest = md5::Md5::digest(data);
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest);
    out
}

/// MD4 (RFC 1320) used for the NTLM NT hash.
pub fn md4(data: &[u8]) -> [u8; 16] {
    fn f(x: u32, y: u32, z: u32) -> u32 {
        (x & y) | (!x & z)
    }
    fn g(x: u32, y: u32, z: u32) -> u32 {
        (x & y) | (x & z) | (y & z)
    }
    fn h(x: u32, y: u32, z: u32) -> u32 {
        x ^ y ^ z
    }
    fn rol(x: u32, n: u32) -> u32 {
        x.rotate_left(n)
    }
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    let mut a: u32 = 0x6745_2301;
    let mut b: u32 = 0xefcd_ab89;
    let mut c: u32 = 0x98ba_dcfe;
    let mut d: u32 = 0x1032_5476;
    for chunk in msg.chunks_exact(64) {
        let mut x = [0u32; 16];
        for (i, slot) in x.iter_mut().enumerate() {
            *slot = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (aa, bb, cc, dd) = (a, b, c, d);
        for i in 0..16 {
            let s = [3, 7, 11, 19][i % 4];
            let (t, target) = match i % 4 {
                0 => (f(b, c, d).wrapping_add(a), 'a'),
                1 => (f(a, b, c).wrapping_add(d), 'd'),
                2 => (f(d, a, b).wrapping_add(c), 'c'),
                _ => (f(c, d, a).wrapping_add(b), 'b'),
            };
            let value = rol(t.wrapping_add(x[i]), s);
            match target {
                'a' => a = value,
                'b' => b = value,
                'c' => c = value,
                _ => d = value,
            }
        }
        const ORDER2: [usize; 16] = [0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15];
        for (i, k) in ORDER2.iter().enumerate() {
            let s = [3, 5, 9, 13][i % 4];
            let (t, target) = match i % 4 {
                0 => (g(b, c, d).wrapping_add(a), 'a'),
                1 => (g(a, b, c).wrapping_add(d), 'd'),
                2 => (g(d, a, b).wrapping_add(c), 'c'),
                _ => (g(c, d, a).wrapping_add(b), 'b'),
            };
            let value = rol(t.wrapping_add(x[*k]).wrapping_add(0x5a82_7999), s);
            match target {
                'a' => a = value,
                'b' => b = value,
                'c' => c = value,
                _ => d = value,
            }
        }
        const ORDER3: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
        for (i, k) in ORDER3.iter().enumerate() {
            let s = [3, 9, 11, 15][i % 4];
            let (t, target) = match i % 4 {
                0 => (h(b, c, d).wrapping_add(a), 'a'),
                1 => (h(a, b, c).wrapping_add(d), 'd'),
                2 => (h(d, a, b).wrapping_add(c), 'c'),
                _ => (h(c, d, a).wrapping_add(b), 'b'),
            };
            let value = rol(t.wrapping_add(x[*k]).wrapping_add(0x6ed9_eba1), s);
            match target {
                'a' => a = value,
                'b' => b = value,
                'c' => c = value,
                _ => d = value,
            }
        }
        a = a.wrapping_add(aa);
        b = b.wrapping_add(bb);
        c = c.wrapping_add(cc);
        d = d.wrapping_add(dd);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a.to_le_bytes());
    out[4..8].copy_from_slice(&b.to_le_bytes());
    out[8..12].copy_from_slice(&c.to_le_bytes());
    out[12..16].copy_from_slice(&d.to_le_bytes());
    out
}

fn hmac_md5(key: &[u8], data: &[u8]) -> [u8; 16] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..16].copy_from_slice(&md5_bytes(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= block[i];
        opad[i] ^= block[i];
    }
    let mut inner_input = Vec::with_capacity(64 + data.len());
    inner_input.extend_from_slice(&ipad);
    inner_input.extend_from_slice(data);
    let inner = md5_bytes(&inner_input);
    let mut outer_input = Vec::with_capacity(64 + 16);
    outer_input.extend_from_slice(&opad);
    outer_input.extend_from_slice(&inner);
    md5_bytes(&outer_input)
}

/// Build an NTLMSSP Type 1 (Negotiate) message.
pub fn ntlm_type1_message() -> Vec<u8> {
    let flags = NEGOTIATE_UNICODE
        | 0x0000_0002 // OEM
        | NEGOTIATE_REQUEST_TARGET
        | NEGOTIATE_NTLM
        | NEGOTIATE_ALWAYS_SIGN
        | NEGOTIATE_EXTENDED_SESSIONSECURITY
        | NEGOTIATE_TARGET_INFO
        | NEGOTIATE_128
        | NEGOTIATE_56;
    let mut msg = Vec::with_capacity(32);
    msg.extend_from_slice(SIGNATURE);
    msg.extend_from_slice(&1u32.to_le_bytes());
    msg.extend_from_slice(&flags.to_le_bytes());
    // DomainNameFields (len, max_len, offset)
    msg.extend_from_slice(&0u16.to_le_bytes());
    msg.extend_from_slice(&0u16.to_le_bytes());
    msg.extend_from_slice(&32u32.to_le_bytes());
    // WorkstationFields
    msg.extend_from_slice(&0u16.to_le_bytes());
    msg.extend_from_slice(&0u16.to_le_bytes());
    msg.extend_from_slice(&32u32.to_le_bytes());
    msg
}

fn read_sec_buffer(msg: &[u8], offset: usize) -> Result<(usize, usize), String> {
    if offset + 8 > msg.len() {
        return Err("NTLM 安全缓冲区被截断".into());
    }
    let len = u16::from_le_bytes([msg[offset], msg[offset + 1]]) as usize;
    let max_len = u16::from_le_bytes([msg[offset + 2], msg[offset + 3]]) as usize;
    let data_offset = u32::from_le_bytes([
        msg[offset + 4],
        msg[offset + 5],
        msg[offset + 6],
        msg[offset + 7],
    ]) as usize;
    let end = data_offset
        .checked_add(max_len.max(len))
        .ok_or_else(|| "NTLM 安全缓冲区偏移溢出".to_string())?;
    if end > msg.len() {
        return Err("NTLM 安全缓冲区超出消息范围".into());
    }
    Ok((data_offset, len))
}

/// Parse an NTLMSSP Type 2 (Challenge) message (raw bytes, already Base64-decoded).
pub fn parse_ntlm_type2(bytes: &[u8]) -> Result<NtlmChallenge, String> {
    if bytes.len() < 32 {
        return Err("NTLM Type 2 质询消息过短".into());
    }
    if &bytes[0..8] != SIGNATURE {
        return Err("NTLM Type 2 缺少 NTLMSSP 签名".into());
    }
    let msg_type = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if msg_type != 2 {
        return Err(format!("期望 NTLM Type 2 消息（收到 type {msg_type}）"));
    }
    let flags = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    let mut server_challenge = [0u8; 8];
    server_challenge.copy_from_slice(&bytes[24..32]);
    let target_info = if bytes.len() >= 48 {
        let (offset, len) = read_sec_buffer(bytes, 40)?;
        if len == 0 {
            Vec::new()
        } else {
            bytes[offset..offset + len].to_vec()
        }
    } else {
        Vec::new()
    };
    Ok(NtlmChallenge {
        flags,
        server_challenge,
        target_info,
    })
}

fn target_info_timestamp(target_info: &[u8]) -> Option<u64> {
    let mut offset = 0usize;
    while offset + 4 <= target_info.len() {
        let av_id = u16::from_le_bytes([target_info[offset], target_info[offset + 1]]);
        let av_len =
            u16::from_le_bytes([target_info[offset + 2], target_info[offset + 3]]) as usize;
        offset += 4;
        if av_id == 0 {
            break;
        }
        if offset + av_len > target_info.len() {
            break;
        }
        if av_id == 7 && av_len == 8 {
            let mut ts = [0u8; 8];
            ts.copy_from_slice(&target_info[offset..offset + 8]);
            return Some(u64::from_le_bytes(ts));
        }
        offset += av_len;
    }
    None
}

fn current_filetime() -> u64 {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    unix_secs
        .saturating_add(11_644_473_600)
        .saturating_mul(10_000_000)
}

fn random_client_challenge() -> [u8; 8] {
    let mut bytes = [0u8; 8];
    let _ = SystemRandom::new().fill(&mut bytes);
    bytes
}

fn write_sec_buffer(buf: &mut Vec<u8>, len: usize, offset: usize) {
    buf.extend_from_slice(&(len as u16).to_le_bytes());
    buf.extend_from_slice(&(len as u16).to_le_bytes());
    buf.extend_from_slice(&(offset as u32).to_le_bytes());
}

/// Build an NTLMSSP Type 3 (Authenticate) message with an NTLMv2 response.
/// `client_challenge` / `timestamp` are injectable for deterministic tests.
pub fn build_ntlm_type3(
    challenge: &NtlmChallenge,
    username_raw: &str,
    password: &str,
    client_challenge: &[u8; 8],
    timestamp_filetime: Option<u64>,
) -> Result<Vec<u8>, String> {
    let (domain, user) = split_ntlm_identity(username_raw);
    if user.is_empty() {
        return Err("NTLM 用户名不能为空".into());
    }
    let nt_hash = md4(&utf16le(password));
    let mut identity = utf16le(&user.to_ascii_uppercase());
    identity.extend_from_slice(&utf16le(&domain));
    let ntlmv2_hash = hmac_md5(&nt_hash, &identity);

    let mut server_and_client = Vec::with_capacity(16);
    server_and_client.extend_from_slice(&challenge.server_challenge);
    server_and_client.extend_from_slice(client_challenge);
    let lm_response = {
        let mut out = Vec::with_capacity(24);
        out.extend_from_slice(&hmac_md5(&ntlmv2_hash, &server_and_client));
        out.extend_from_slice(client_challenge);
        out
    };

    let timestamp = timestamp_filetime
        .or_else(|| target_info_timestamp(&challenge.target_info))
        .unwrap_or_else(current_filetime);
    let mut blob = Vec::with_capacity(28 + challenge.target_info.len() + 8);
    blob.extend_from_slice(&[0x01, 0x01, 0x00, 0x00]);
    blob.extend_from_slice(&[0, 0, 0, 0]);
    blob.extend_from_slice(&timestamp.to_le_bytes());
    blob.extend_from_slice(client_challenge);
    blob.extend_from_slice(&[0, 0, 0, 0]);
    blob.extend_from_slice(&challenge.target_info);
    if challenge.target_info.is_empty() {
        blob.extend_from_slice(&[0, 0, 0, 0]);
    }
    blob.extend_from_slice(&[0, 0, 0, 0]);

    let mut proof_input = Vec::with_capacity(8 + blob.len());
    proof_input.extend_from_slice(&challenge.server_challenge);
    proof_input.extend_from_slice(&blob);
    let nt_proof = hmac_md5(&ntlmv2_hash, &proof_input);
    let mut nt_response = Vec::with_capacity(16 + blob.len());
    nt_response.extend_from_slice(&nt_proof);
    nt_response.extend_from_slice(&blob);

    let domain_bytes = utf16le(&domain);
    let user_bytes = utf16le(&user);
    let workstation_bytes = utf16le("APILOGUE");
    let flags = (challenge.flags
        & (NEGOTIATE_UNICODE
            | NEGOTIATE_REQUEST_TARGET
            | NEGOTIATE_NTLM
            | NEGOTIATE_ALWAYS_SIGN
            | NEGOTIATE_EXTENDED_SESSIONSECURITY
            | NEGOTIATE_TARGET_INFO
            | NEGOTIATE_128
            | NEGOTIATE_56))
        | NEGOTIATE_UNICODE
        | NEGOTIATE_NTLM
        | NEGOTIATE_EXTENDED_SESSIONSECURITY
        | NEGOTIATE_ALWAYS_SIGN;

    let header_len = 64usize;
    let domain_offset = header_len;
    let user_offset = domain_offset + domain_bytes.len();
    let workstation_offset = user_offset + user_bytes.len();
    let lm_offset = workstation_offset + workstation_bytes.len();
    let nt_offset = lm_offset + lm_response.len();

    let mut msg = Vec::with_capacity(nt_offset + nt_response.len());
    msg.extend_from_slice(SIGNATURE);
    msg.extend_from_slice(&3u32.to_le_bytes());
    write_sec_buffer(&mut msg, lm_response.len(), lm_offset);
    write_sec_buffer(&mut msg, nt_response.len(), nt_offset);
    write_sec_buffer(&mut msg, domain_bytes.len(), domain_offset);
    write_sec_buffer(&mut msg, user_bytes.len(), user_offset);
    write_sec_buffer(&mut msg, workstation_bytes.len(), workstation_offset);
    write_sec_buffer(&mut msg, 0, nt_offset + nt_response.len());
    msg.extend_from_slice(&flags.to_le_bytes());
    msg.extend_from_slice(&domain_bytes);
    msg.extend_from_slice(&user_bytes);
    msg.extend_from_slice(&workstation_bytes);
    msg.extend_from_slice(&lm_response);
    msg.extend_from_slice(&nt_response);
    Ok(msg)
}

/// Build an NTLMv2 Type 3 message using a fresh random client challenge.
pub fn ntlm_type3_message(
    challenge: &NtlmChallenge,
    username_raw: &str,
    password: &str,
) -> Result<Vec<u8>, String> {
    let client_challenge = random_client_challenge();
    build_ntlm_type3(
        challenge,
        username_raw,
        password,
        &client_challenge,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md4_and_hmac_md5_match_rfc_vectors() {
        let hex = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        };
        assert_eq!(hex(&md4(b"")), "31d6cfe0d16ae931b73c59d7e0c089c0");
        assert_eq!(hex(&md4(b"a")), "bde52cb31de33e46245e05fbdbd6fb24");
        assert_eq!(hex(&md4(b"abc")), "a448017aaf21d8525fc10ae87aa6729d");
        assert_eq!(
            hex(&md4(b"message digest")),
            "d9130a8164549fe818874806e1c7014b"
        );
        // RFC 2202 HMAC-MD5 test case 1.
        assert_eq!(
            hex(&hmac_md5(&[0x0b; 16], b"Hi There")),
            "9294727a3638bb1c13f48ef8158bfc9d"
        );
        // RFC 2202 test case 2.
        assert_eq!(
            hex(&hmac_md5(b"Jefe", b"what do ya want for nothing?")),
            "750c783e6ab0b503eaa86e310a5db738"
        );
    }

    #[test]
    fn ntlm_type2_parser_and_type3_builder_work() {
        // Build a minimal Type 2 challenge message.
        let target_info = vec![
            0x02, 0x00, 0x08, 0x00, b'D', 0, b'O', 0, b'M', 0, b'A', 0, b'I', 0, b'N', 0,
            0x07, 0x00, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00,
        ];
        let mut type2 = Vec::new();
        type2.extend_from_slice(SIGNATURE);
        type2.extend_from_slice(&2u32.to_le_bytes());
        type2.extend_from_slice(&0u16.to_le_bytes()); // target name len
        type2.extend_from_slice(&0u16.to_le_bytes());
        type2.extend_from_slice(&48u32.to_le_bytes());
        type2.extend_from_slice(&(NEGOTIATE_UNICODE | NEGOTIATE_NTLM | NEGOTIATE_EXTENDED_SESSIONSECURITY | NEGOTIATE_TARGET_INFO).to_le_bytes());
        type2.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]); // challenge
        type2.extend_from_slice(&[0u8; 8]); // reserved
        type2.extend_from_slice(&(target_info.len() as u16).to_le_bytes());
        type2.extend_from_slice(&(target_info.len() as u16).to_le_bytes());
        type2.extend_from_slice(&48u32.to_le_bytes());
        type2.extend_from_slice(&[0u8; 8]); // version
        type2.extend_from_slice(&target_info);
        // Note: offset 48 points to version bytes, so adjust target_info offset to 56.
        let offset = 56u32.to_le_bytes();
        type2[44..48].copy_from_slice(&offset);

        let challenge = parse_ntlm_type2(&type2).unwrap();
        assert_eq!(challenge.server_challenge, [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(challenge.target_info, target_info);
        assert!(parse_ntlm_type2(b"bad").is_err());
        let bad_type = {
            let mut m = type2.clone();
            m[8] = 1;
            m
        };
        assert!(parse_ntlm_type2(&bad_type).is_err());

        let type1 = ntlm_type1_message();
        assert_eq!(&type1[..8], SIGNATURE);
        assert_eq!(u32::from_le_bytes([type1[8], type1[9], type1[10], type1[11]]), 1);
        assert_eq!(type1.len(), 32);

        // Deterministic Type3 message.
        let type3 = build_ntlm_type3(
            &challenge,
            "DOMAIN\\alice",
            "Password123",
            &[9, 8, 7, 6, 5, 4, 3, 2],
            Some(0x0102030405060708),
        )
        .unwrap();
        assert_eq!(&type3[..8], SIGNATURE);
        assert_eq!(u32::from_le_bytes([type3[8], type3[9], type3[10], type3[11]]), 3);
        let (lm_off, lm_len) = read_sec_buffer(&type3, 12).unwrap();
        let (nt_off, nt_len) = read_sec_buffer(&type3, 20).unwrap();
        let (dom_off, dom_len) = read_sec_buffer(&type3, 28).unwrap();
        let (user_off, user_len) = read_sec_buffer(&type3, 36).unwrap();
        assert_eq!(lm_len, 24);
        assert!(nt_len > 16);
        let domain = String::from_utf16_lossy(
            &type3[dom_off..dom_off + dom_len]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        );
        let user = String::from_utf16_lossy(
            &type3[user_off..user_off + user_len]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        );
        assert_eq!(domain, "DOMAIN");
        assert_eq!(user, "alice");
        assert_eq!(lm_off + 24, lm_off + lm_len);
        assert!(nt_off > lm_off);

        // Independent expected NTProofStr computed with the NTLMv2 formula.
        let nt_hash = md4(&utf16le("Password123"));
        let mut id = utf16le("ALICE");
        id.extend_from_slice(&utf16le("DOMAIN"));
        let v2_hash = hmac_md5(&nt_hash, &id);
        let mut blob = vec![1, 1, 0, 0, 0, 0, 0, 0];
        blob.extend_from_slice(&0x0102030405060708u64.to_le_bytes());
        blob.extend_from_slice(&[9, 8, 7, 6, 5, 4, 3, 2]);
        blob.extend_from_slice(&[0, 0, 0, 0]);
        blob.extend_from_slice(&target_info);
        blob.extend_from_slice(&[0, 0, 0, 0]);
        let mut input = vec![1, 2, 3, 4, 5, 6, 7, 8];
        input.extend_from_slice(&blob);
        let expected_proof = hmac_md5(&v2_hash, &input);
        assert_eq!(&type3[nt_off..nt_off + 16], &expected_proof);
        assert_eq!(&type3[nt_off + 16..], &blob[..]);
        assert_eq!(
            split_ntlm_identity("DOMAIN\\alice"),
            ("DOMAIN".into(), "alice".into())
        );
        assert_eq!(
            split_ntlm_identity("alice@example.com"),
            (String::new(), "alice@example.com".into())
        );
        assert!(build_ntlm_type3(&challenge, "DOMAIN\\", "pw", &[0; 8], Some(1)).is_err());
    }
}
