use super::Session;
use std::cell::RefCell;

thread_local! {
    static SESSION:RefCell<Session>=RefCell::default();
    static BUFFER:RefCell<Vec<u8>>=RefCell::default();
}

// The worker owns the instance. Each pointer is valid until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|v| {
        v.resize(len, 0);
        v.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn process() -> *const u8 {
    BUFFER.with_borrow_mut(|v| {
        let reply = SESSION.with_borrow_mut(|s| s.request(v));
        *v = serde_json::to_vec(&reply).unwrap();
        v.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn length() -> usize {
    BUFFER.with_borrow(Vec::len)
}

#[unsafe(no_mangle)]
pub extern "C" fn take_pdf() -> *const u8 {
    BUFFER.with_borrow_mut(|v| {
        *v = SESSION.with_borrow_mut(|s| std::mem::take(&mut s.output));
        v.as_ptr()
    })
}
