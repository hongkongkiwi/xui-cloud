/// Generate a random lowercase alphanumeric token of `len` characters.
pub fn random_token(len: usize) -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let bytes = random_bytes(len);
    bytes
        .iter()
        .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
        .collect()
}

/// UUID-v4-shaped identifier from the platform RNG.
pub fn new_uuid() -> String {
    let b = random_bytes(16);
    let mut out = String::with_capacity(36);
    for (i, byte) in b.iter().enumerate() {
        if i == 4 || i == 6 || i == 8 || i == 10 {
            out.push('-');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    if getrandom(&mut buf).is_err() {
        for (i, b) in buf.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(31);
        }
    }
    buf
}

/// Cloudflare injects `crypto.getRandomValues` into the Workers runtime.
fn getrandom(buf: &mut [u8]) -> Result<(), ()> {
    use wasm_bindgen::{JsCast, JsValue};
    use worker::js_sys;

    let global = js_sys::global();
    let crypto = js_sys::Reflect::get(&global, &JsValue::from_str("crypto")).map_err(|_| ())?;
    let get_random =
        js_sys::Reflect::get(&crypto, &JsValue::from_str("getRandomValues")).map_err(|_| ())?;
    let func: js_sys::Function = get_random.dyn_into().map_err(|_| ())?;
    let arr = js_sys::Uint8Array::new_with_length(buf.len() as u32);
    func.call1(&crypto, &arr).map_err(|_| ())?;
    arr.copy_to(buf);
    Ok(())
}
