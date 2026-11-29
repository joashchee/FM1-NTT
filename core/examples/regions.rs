//! A firmware package's region table: the app area and the entries of its directory (app.bin, VM, PRCT, BTIF, USR, ...), each one's flash offset and size,
//! as the vendored package reader finds them. Reads the file only.   cargo run --release --example regions -- FIRMWARE.fwsc
fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: regions FIRMWARE.fwsc");
        return;
    };
    let file = std::fs::read(&path).expect("cannot read the package");
    let (_, identity) = fm1_soc::fwsc::container(&file);
    let u = fm1_soc::fwsc::unpack(&file).expect("not a package the reader takes");
    println!("{path}: identity {identity}, flash image {:#x} bytes, key {:#06x}", u.raw.len(), u.key);
    println!("app area      [{:#07x}, {:#07x})  {:#x} bytes; protected image to {:#07x}", u.area, u.area + u.size, u.size, u.end);
    for h in &u.dir {
        // a file in the area (flags 0x82: app.bin, cfg_tool.bin, DX7.bin) has its offset inside the area; a reserved area's (0x12, 0x92) is a flash offset
        let at = if h.flags == 0x82 { u.area + h.offset } else { h.offset };
        println!("{:<12}  [{:#07x}, {:#07x})  {:#x} bytes  flags {:#04x}", h.name, at, at + h.size, h.size, h.flags);
    }
    // past the area: the EXT_RESERVED directory (V16 finds its USER bank through it), 32-byte heads up to the protected image's end
    let tail = &u.xip[u.size.min(u.xip.len())..(u.end - u.area).min(u.xip.len())];
    if let Some(i) = tail.windows(12).position(|w| w == b"EXT_RESERVED") {
        let mut o = i.saturating_sub(16) & !3;
        println!("EXT_RESERVED directory at {:#07x}:", u.area + u.size + o);
        while o + 32 <= tail.len() {
            let h = &tail[o..o + 32];
            let name: String = h[16..32].iter().take_while(|&&c| c != 0 && c.is_ascii_graphic()).map(|&c| c as char).collect();
            if name.is_empty() {
                break;
            }
            let rd = |k: usize| u32::from_le_bytes([h[k], h[k + 1], h[k + 2], h[k + 3]]) as usize;
            println!("  {:<12}  [{:#07x}, {:#07x})  {:#x} bytes  flags {:#04x}", name, rd(4), rd(4) + rd(8), rd(8), h[12]);
            if name == "EXT_RESERVED" {
                o += rd(4); // its entries follow at its own offset (relative to its head)
                continue;
            }
            if u16::from_le_bytes([h[14], h[15]]) != 0 {
                break;
            }
            o += 32;
        }
    }
    if let Some((base, data)) = &u.res {
        println!("resources     [{:#07x}, {:#07x})  {:#x} bytes", base, base + data.len(), data.len());
    }
}
