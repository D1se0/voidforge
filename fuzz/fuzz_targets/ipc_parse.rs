#![no_main]
use libfuzzer_sys::fuzz_target;
use voidforge_core::ipc::protocol::*;

fuzz_target!(|data: &[u8]| {
    let _ = peek_id(data);
    if let Ok(e) = parse_line(data) {
        // whatever is accepted must be valid and name-able
        assert!(e.req.validate().is_ok());
        let _ = e.req.name();
    }
});
