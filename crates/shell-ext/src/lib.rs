//! The Explorer extension (Phase 21, docs/specs/shell-extension.md): `sinephile_shell_ext.dll`, a COM server with one
//! class, the thumbnail provider. Registered per user by crates/shell's manifest; Explorer finds it through
//! `DllGetClassObject`.

pub mod mark;
#[cfg(windows)]
pub mod thumb;

/// Providers alive, plus `LockServer` locks: while above zero, the DLL must stay loaded.
pub static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(windows)]
pub use server::CLSID;

#[cfg(windows)]
pub mod server {
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;

    use windows::core::{implement, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT};
    use windows::Win32::Foundation::{
        CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, S_FALSE, S_OK,
    };
    use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};

    use crate::thumb::ThumbnailProvider;

    /// The thumbnail provider's class.
    pub const CLSID: GUID = GUID::from_u128(0x3d48f63f_d5bd_4c28_b6af_e2d07b51d7a9);

    #[implement(IClassFactory)]
    struct Factory;

    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(
            &self,
            outer: Ref<'_, IUnknown>,
            iid: *const GUID,
            object: *mut *mut c_void,
        ) -> Result<()> {
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let provider: IUnknown = ThumbnailProvider::new().into();
            // SAFETY: `iid` and `object` are the caller's, as for any QueryInterface.
            unsafe { provider.query(iid, object).ok() }
        }

        fn LockServer(&self, lock: BOOL) -> Result<()> {
            if lock.as_bool() {
                crate::LIVE.fetch_add(1, Ordering::SeqCst);
            } else {
                crate::LIVE.fetch_sub(1, Ordering::SeqCst);
            }
            Ok(())
        }
    }

    /// COM's entry point: the class factory for [`CLSID`].
    ///
    /// # Safety
    /// Called by COM with valid pointers, as the function's contract says.
    #[no_mangle]
    pub unsafe extern "system" fn DllGetClassObject(
        clsid: *const GUID,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> HRESULT {
        if object.is_null() || clsid.is_null() {
            return E_POINTER;
        }
        // SAFETY: checked non-null above.
        unsafe {
            *object = std::ptr::null_mut();
            if *clsid != CLSID {
                return CLASS_E_CLASSNOTAVAILABLE;
            }
            let factory: IClassFactory = Factory.into();
            factory.query(iid, object)
        }
    }

    /// Whether Windows may unload the DLL: only with no provider alive and no lock held, so an uninstall can delete
    /// it once Explorer has let it go.
    #[no_mangle]
    pub extern "system" fn DllCanUnloadNow() -> HRESULT {
        if crate::LIVE.load(Ordering::SeqCst) == 0 {
            S_OK
        } else {
            S_FALSE
        }
    }
}
