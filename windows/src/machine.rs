use std::env;
use std::thread;

use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::core::{HSTRING, w};

pub const GB: u64 = 1 << 30;

/// The bytes the user can still store on the disk that holds the app's data.
pub fn free_disk() -> u64 {
    let directory = HSTRING::from(env::var_os("LOCALAPPDATA").expect("Windows sets LOCALAPPDATA").as_os_str());
    let mut free = 0;
    let _ = unsafe { GetDiskFreeSpaceExW(&directory, Some(&mut free), None, None) };
    free
}

/// The processor's name and the memory in GB, on one line.
pub fn description() -> String {
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let mut processor = [0_u16; 128];
    let mut size = size_of_val(&processor) as u32;
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut memory);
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
    let processor = String::from_utf16_lossy(&processor[..length]);
    format!("{} · {} GB memory", processor.trim(), (memory.ullTotalPhys + GB / 2) / GB)
}

/// How many threads the Cohere and Nile-Chat models run on: about one per core, as two on one core don't help them.
pub fn model_threads() -> i32 {
    let processors = thread::available_parallelism().map_or(1, usize::from);
    (processors / 2).clamp(processors.min(4), 8) as i32
}
