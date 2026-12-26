use std::slice;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CByteSlice {
    pub ptr: *const u8,
    pub len: usize,
}
impl CByteSlice {
    pub fn from_slice(bytes: &[u8]) -> Self {
        Self {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
        }
    }
    /// # Safety
    /// 调用方须保证 `ptr` 在调用期间有效且指向至少 `len` 字节。
    pub unsafe fn as_slice<'a>(self) -> &'a [u8] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

/// 插件返回、插件 `free` 回收的 boxed byte slice。
#[repr(C)]
#[derive(Debug)]
pub struct CByteBuf {
    pub ptr: *mut u8,
    pub len: usize,
}
impl CByteBuf {
    pub fn from_vec(bytes: Vec<u8>) -> Self {
        let boxed = bytes.into_boxed_slice();
        let len = boxed.len();
        Self {
            ptr: Box::into_raw(boxed) as *mut u8,
            len,
        }
    }
    /// # Safety
    /// 只能用于本模块 `from_vec` 创建且未被回收的指针。
    pub unsafe fn free_box(self) {
        if self.ptr.is_null() {
            return;
        }
        unsafe {
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                self.ptr, self.len,
            )));
        }
    }
    /// # Safety
    /// 指针须来自当前加载的插件 vtable 返回缓冲区。
    pub unsafe fn copy_bytes(&self) -> Vec<u8> {
        if self.ptr.is_null() || self.len == 0 {
            Vec::new()
        } else {
            unsafe { slice::from_raw_parts(self.ptr, self.len).to_vec() }
        }
    }
}

pub type ExternSpecs = extern "C" fn() -> CByteBuf;
pub type ExternAssess = extern "C" fn(CByteSlice) -> CByteBuf;
pub type ExternExecute = extern "C" fn(CByteSlice) -> CByteBuf;
pub type ExternFree = extern "C" fn(CByteBuf);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CPluginVTable {
    pub abi_version: u32,
    pub specs: ExternSpecs,
    pub assess: ExternAssess,
    pub execute: ExternExecute,
    pub free: ExternFree,
}

pub type PluginEntryFn = unsafe extern "C" fn() -> CPluginVTable;
pub const C_ENTRY_SYMBOL: &[u8] = b"pangu_plugin_vtable\0";
