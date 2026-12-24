//! present LEFT TOP STEP BITS: say when Windows itself put each frame number on the
//! screen, from the times that desktop duplication gives.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::core::{Interface, Result};

fn main() -> Result<()> {
    let args: Vec<f64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().unwrap())
        .collect();
    let [left, top, step, bits] = args[..] else {
        panic!("present LEFT TOP STEP BITS");
    };
    let (left, top, bits) = (left as u32, top as u32, bits as usize);
    let width = (step * (bits - 1) as f64) as u32 + 2;
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut found = None;
        for a in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(a) else {
                break;
            };
            if let Ok(output) = adapter.EnumOutputs(0) {
                found = Some((adapter, output));
                break;
            }
        }
        let (adapter, output) = found.expect("no screen");
        let adapter: IDXGIAdapter = adapter.cast()?;
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let (device, context) = (device.unwrap(), context.unwrap());
        let copies = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
        let wanted = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: 1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut row = None;
        device.CreateTexture2D(&wanted, None, Some(&mut row))?;
        let row = row.unwrap();
        let part = D3D11_BOX {
            left,
            top,
            front: 0,
            right: left + width,
            bottom: top + 1,
            back: 1,
        };
        let mut frequency = 0;
        QueryPerformanceFrequency(&mut frequency)?;
        let mut last = usize::MAX;
        println!("ready");
        loop {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut screen = None;
            match copies.AcquireNextFrame(500, &mut info, &mut screen) {
                Err(why) if why.code() == DXGI_ERROR_WAIT_TIMEOUT => continue,
                other => other?,
            }
            if let Some(screen) = screen.filter(|_| info.LastPresentTime != 0) {
                let screen: ID3D11Texture2D = screen.cast()?;
                context.CopySubresourceRegion(&row, 0, 0, 0, 0, &screen, 0, Some(&part));
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                context.Map(&row, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                let number = (0..bits)
                    .map(|bit| {
                        let x = ((step * bit as f64) as usize).min(width as usize - 1);
                        let level = *map.pData.cast::<u8>().add(4 * x);
                        usize::from(level > 128) << bit
                    })
                    .sum();
                context.Unmap(&row, 0);
                if number != last {
                    last = number;
                    let mut ticks = 0;
                    QueryPerformanceCounter(&mut ticks)?;
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_secs_f64();
                    let ago = (ticks - info.LastPresentTime) as f64 / frequency as f64;
                    println!("shown {number} {:.6}", now - ago);
                    let _ = std::io::stdout().flush();
                }
            }
            copies.ReleaseFrame()?;
        }
    }
}
