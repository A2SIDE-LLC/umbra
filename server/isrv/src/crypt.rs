//! 서버 쪽 암호화 (정품 ng CryptManager, eg/eh NettyEncryptingDecoder/Encoder, 공용 본체 ef).
//!
//! - 키쌍: KeyPairGenerator("RSA").initialize(1024) — 서버 시작 때 한 번 (ng.b(), ko DedicatedServer "Generating keypair")
//! - 공개키 전송 형식: PublicKey.getEncoded() = X.509 SubjectPublicKeyInfo DER (jh S01 EncryptionRequest)
//! - RSA 복호: Cipher.getInstance("RSA") = RSA/ECB/PKCS1Padding, 개인키로 (ng.b(Key, byte[]) → mode 2)
//! - 서버 해시: SHA-1(serverId ISO_8859_1 + 공유키 + 공개키 DER) → new BigInteger(..).toString(16) (ng.a(String,PublicKey,SecretKey), lo)
//! - 스트림: AES/CFB8/NoPadding, IV = 키, 방향마다 Cipher 따로 (ng.a(int, Key))
//!
//! 클라(src/auth/crypt.rs)와 같은 정품을 옮겼지만 크레이트가 달라 따로 쓴다 (isrv 는 클라에 의존하지 않는다).

use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
use aes::Aes128;
use rsa::pkcs8::EncodePublicKey;
use sha1::{Digest, Sha1};
use std::io::{self, Read};

/// 서버 RSA 키쌍 (MinecraftServer.H KeyPair)
pub struct KeyPair {
    private: rsa::RsaPrivateKey,
    /// X.509 DER (getEncoded)
    pub public_der: Vec<u8>,
}

impl KeyPair {
    /// ng.b(): RSA 1024
    pub fn generate() -> io::Result<KeyPair> {
        let private = rsa::RsaPrivateKey::new(&mut rand::rngs::OsRng, 1024).map_err(|e| io::Error::other(format!("Key pair generation failed: {e}")))?;
        let public_der = private.to_public_key().to_public_key_der().map_err(|e| io::Error::other(format!("{e}")))?.as_bytes().to_vec();
        Ok(KeyPair { private, public_der })
    }

    /// ng.b(Key, byte[]): RSA/ECB/PKCS1Padding 복호. 정품은 실패하면 null (예외를 찍고 삼킴) → None
    pub fn decrypt(&self, data: &[u8]) -> Option<Vec<u8>> {
        self.private.decrypt(rsa::Pkcs1v15Encrypt, data).ok()
    }

    /// 시험용: 공개키로 암호화 (클라 몫)
    #[doc(hidden)]
    pub fn encrypt_with_public(der: &[u8], data: &[u8]) -> io::Result<Vec<u8>> {
        use rsa::pkcs8::DecodePublicKey;
        let pk = rsa::RsaPublicKey::from_public_key_der(der).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e}")))?;
        pk.encrypt(&mut rand::rngs::OsRng, rsa::Pkcs1v15Encrypt, data).map_err(|e| io::Error::other(format!("{e}")))
    }
}

/// 검증 토큰 4바이트 (lo.e = new byte[4], Random.nextBytes). 정품은 java.util.Random — 여기선 OS 난수
pub fn verify_token() -> [u8; 4] {
    use rand::RngCore;
    let mut t = [0u8; 4];
    rand::rngs::OsRng.fill_bytes(&mut t);
    t
}

/// Java String.getBytes("ISO_8859_1") — 0..255 밖 문자는 '?'
fn iso_8859_1(s: &str) -> Vec<u8> {
    s.chars().map(|c| if (c as u32) < 256 { c as u32 as u8 } else { b'?' }).collect()
}

/// `new BigInteger(bytes).toString(16)` — 부호 있는 2의 보수, 음수면 '-' + 절댓값, 앞 0 없음
pub fn java_hex_digest(d: &[u8]) -> String {
    let neg = d.first().is_some_and(|b| b & 0x80 != 0);
    let mut v = d.to_vec();
    if neg {
        let mut carry = true;
        for b in v.iter_mut().rev() {
            *b = !*b;
            if carry {
                let (n, c) = b.overflowing_add(1);
                *b = n;
                carry = c;
            }
        }
    }
    let hex: String = v.iter().map(|b| format!("{b:02x}")).collect();
    let t = hex.trim_start_matches('0');
    let t = if t.is_empty() { "0" } else { t };
    if neg {
        format!("-{t}")
    } else {
        t.to_string()
    }
}

/// lo 의 `new BigInteger(ng.a(serverId, publicKey, secretKey)).toString(16)`
pub fn server_hash(server_id: &str, shared: &[u8], pubkey_der: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(iso_8859_1(server_id));
    h.update(shared);
    h.update(pubkey_der);
    java_hex_digest(&h.finalize())
}

/// AES-128-CFB8, IV = 키, 한 방향 전용
pub struct Cfb8 {
    aes: Aes128,
    iv: [u8; 16],
}

impl Cfb8 {
    pub fn new(key: &[u8; 16]) -> Cfb8 {
        Cfb8 { aes: Aes128::new(GenericArray::from_slice(key)), iv: *key }
    }

    /// 제자리 암호화 (eh: 보내는 쪽)
    pub fn encrypt(&mut self, data: &mut [u8]) {
        let mut blk = GenericArray::default();
        for b in data.iter_mut() {
            blk.copy_from_slice(&self.iv);
            self.aes.encrypt_block(&mut blk);
            let c = *b ^ blk[0];
            self.iv.copy_within(1.., 0);
            self.iv[15] = c;
            *b = c;
        }
    }

    /// 제자리 복호화 (eg: 받는 쪽). 클라→서버 쪽은 작은 패킷뿐이라 바이트 단위 직렬로 충분하다
    pub fn decrypt(&mut self, data: &mut [u8]) {
        let mut blk = GenericArray::default();
        for b in data.iter_mut() {
            blk.copy_from_slice(&self.iv);
            self.aes.encrypt_block(&mut blk);
            let c = *b;
            *b ^= blk[0];
            self.iv.copy_within(1.., 0);
            self.iv[15] = c;
        }
    }
}

/// 소켓 읽기 + (켜졌으면) 복호화. BufReader 안쪽 = 파이프라인 splitter 앞 "decrypt" (ek.a(SecretKey)) — 압축 해제보다 바깥
pub struct CryptRead<R> {
    pub inner: R,
    pub dec: Option<Cfb8>,
}

impl<R: Read> Read for CryptRead<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if let Some(d) = &mut self.dec {
            d.decrypt(&mut buf[..n]);
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha_hex(name: &str) -> String {
        java_hex_digest(&Sha1::digest(name.as_bytes()))
    }

    /// wiki.vg Protocol Encryption 의 알려진 값 (정품 BigInteger.toString(16) 결과)
    #[test]
    fn server_hash_known_values() {
        assert_eq!(sha_hex("Notch"), "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48");
        assert_eq!(sha_hex("jeb_"), "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1");
        assert_eq!(sha_hex("simon"), "88e16a1019277b15d58faf0541e11910eb756f6");
        // server_hash 경로 (serverId + 공유키 + 공개키 이어 붙이기)
        assert_eq!(server_hash("jeb_", &[], &[]), "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1");
        assert_eq!(server_hash("", b"No", b"tch"), "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48");
        assert_eq!(server_hash("si", b"m", b"on"), "88e16a1019277b15d58faf0541e11910eb756f6");
        assert_eq!(java_hex_digest(&[0, 0, 1]), "1");
        assert_eq!(java_hex_digest(&[0xff]), "-1");
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// NIST SP 800-38A F.3.7 CFB8-AES128
    #[test]
    fn cfb8_nist_vector() {
        let key: [u8; 16] = unhex("2b7e151628aed2a6abf7158809cf4f3c").try_into().unwrap();
        let iv: [u8; 16] = unhex("000102030405060708090a0b0c0d0e0f").try_into().unwrap();
        let pt = unhex("6bc1bee22e409f96e93d7e117393172aae2d");
        let ct = unhex("3b79424c9c0dd436bace9e0ed4586a4f32b9");
        let mut e = Cfb8::new(&key);
        e.iv = iv;
        let mut v = pt.clone();
        e.encrypt(&mut v[..5]);
        e.encrypt(&mut v[5..]);
        assert_eq!(v, ct);
        let mut d = Cfb8::new(&key);
        d.iv = iv;
        d.decrypt(&mut v);
        assert_eq!(v, pt);
    }

    #[test]
    fn rsa_keypair_roundtrip() {
        let kp = KeyPair::generate().unwrap();
        // X.509 SubjectPublicKeyInfo: SEQUENCE … rsaEncryption OID 1.2.840.113549.1.1.1, 1024비트 = 162바이트
        assert_eq!(kp.public_der.len(), 162);
        assert_eq!(&kp.public_der[..2], &[0x30, 0x81]);
        let ct = KeyPair::encrypt_with_public(&kp.public_der, b"0123456789abcdef").unwrap();
        assert_eq!(ct.len(), 128);
        assert_eq!(kp.decrypt(&ct).unwrap(), b"0123456789abcdef");
        assert!(kp.decrypt(&[0u8; 128]).is_none());
        assert!(kp.decrypt(b"short").is_none());
    }
}
