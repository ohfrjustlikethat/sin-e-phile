//! Appendix F, I64: the pad's system menu sleeps or shuts down the PC, which needs this process's shutdown privilege
//! switched on. Only the privilege is tested: sleeping or shutting down the machine running the tests is not a test.
#![cfg(windows)]

use sinephile_desktop::win::enable_privilege;
use windows::Win32::Security::{SE_SHUTDOWN_NAME, SE_TCB_NAME};

#[test]
fn the_shutdown_privilege_is_switched_on() {
    enable_privilege(SE_SHUTDOWN_NAME).expect("every account holds it");
}

#[test]
fn a_privilege_the_account_does_not_hold_is_an_error() {
    // "Act as part of the operating system": held by the system account only.
    assert!(enable_privilege(SE_TCB_NAME).is_err());
}
