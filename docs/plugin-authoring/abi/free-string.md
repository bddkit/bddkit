# `bddkit_free_string`

```rust
/// # Safety
/// `s` must be a pointer this library returned and has not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bddkit_free_string(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}
```

The host copies every reply and immediately hands the original pointer back to this function. It never frees plugin memory itself, and you must not free host memory: the `*const c_char` request pointer belongs to the host and is valid only for the duration of the call.
