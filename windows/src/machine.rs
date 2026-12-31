use std::env;
use std::thread;

use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{
    GlobalMemoryStatusEx, IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_ARM64, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
use windows::core::{HSTRING, w};

pub const GB: u64 = 1 << 30;

/// The bytes the user can still store on the disk that holds the app's data.
pub fn free_disk() -> u64 {
    let directory = HSTRING::from(env::var_os("LOCALAPPDATA").expect("Windows sets LOCALAPPDATA").as_os_str());
    let mut free = 0;
    let _ = unsafe { GetDiskFreeSpaceExW(&directory, Some(&mut free), None, None) };
    free
}

/// The memory in bytes, rounded to whole GB, as Windows leaves out what the hardware reserves.
pub fn memory() -> u64 {
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut memory) };
    (memory.ullTotalPhys + GB / 2) / GB * GB
}

/// Whether the processor has the instructions that transcribe.cpp and llama.cpp are built for.
pub fn has_avx2() -> bool {
    is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2")
}

/// Whether Windows translates the app's x64 code for an ARM processor.
pub fn is_emulated() -> bool {
    let (mut process, mut native) = (IMAGE_FILE_MACHINE::default(), IMAGE_FILE_MACHINE::default());
    let _ = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, Some(&mut native)) };
    native == IMAGE_FILE_MACHINE_ARM64
}

/// The processor's name.
pub fn processor() -> String {
    let mut processor = [0_u16; 128];
    let mut size = size_of_val(&processor) as u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("Hardware\\Description\\System\\CentralProcessor\\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(processor.as_mut_ptr().cast()),
            Some(&mut size),
        );
    }
    let length = processor.iter().position(|&unit| unit == 0).unwrap_or(processor.len());
    String::from_utf16_lossy(&processor[..length]).trim().to_string()
}

/// How many threads the Cohere and Nile-Chat models run on: about one per core, as two on one core don't help them. One
/// processor stays free, because ggml's threads wait for each other in a busy loop: with a thread on every processor, one
/// other busy program makes a translation take ten times as long.
pub fn model_threads() -> i32 {
    let processors = thread::available_parallelism().map_or(1, usize::from);
    (processors / 2).clamp((processors - 1).clamp(1, 3), 8) as i32
}
