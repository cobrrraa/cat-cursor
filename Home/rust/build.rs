use std::env;
use std::fs;
use std::path::PathBuf;

fn push_resource(out: &mut Vec<u8>, res_type: u16, res_id: u16, data: &[u8]) {
    let data_size = data.len() as u32;
    let header_size = 32u32;
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&header_size.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_type.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&0x1030u16.to_le_bytes()); // MemoryFlags (MOVEABLE | PURE | DISCARDABLE)
    out.extend_from_slice(&0x0409u16.to_le_bytes()); // LanguageId (en-US)
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let windows_dir = manifest_dir.join("..").join("windows");
    let ico_path = windows_dir.join("paw.ico");
    let xml_path = windows_dir.join("app.manifest");
    println!("cargo:rerun-if-changed={}", ico_path.display());
    println!("cargo:rerun-if-changed={}", xml_path.display());

    let mut res = Vec::new();
    // 32-byte empty Win32 .res header
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    res.extend_from_slice(&0xFFFFu16.to_le_bytes());
    res.extend_from_slice(&0x0000u16.to_le_bytes());
    res.extend_from_slice(&0xFFFFu16.to_le_bytes());
    res.extend_from_slice(&0x0000u16.to_le_bytes());
    res.extend_from_slice(&[0u8; 16]);

    // Embed paw.ico (RT_ICON = 3, RT_GROUP_ICON = 14)
    if let Ok(ico) = fs::read(&ico_path) {
        if ico.len() >= 6 {
            let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
            if ico.len() >= 6 + count * 16 {
                let mut grp = Vec::with_capacity(6 + count * 14);
                grp.extend_from_slice(&ico[0..6]);
                for i in 0..count {
                    let off = 6 + i * 16;
                    let bytes_in_res = u32::from_le_bytes([
                        ico[off + 8],
                        ico[off + 9],
                        ico[off + 10],
                        ico[off + 11],
                    ]) as usize;
                    let img_off = u32::from_le_bytes([
                        ico[off + 12],
                        ico[off + 13],
                        ico[off + 14],
                        ico[off + 15],
                    ]) as usize;
                    let id = (i + 1) as u16;
                    if img_off + bytes_in_res <= ico.len() {
                        push_resource(&mut res, 3, id, &ico[img_off..img_off + bytes_in_res]);
                    }
                    grp.extend_from_slice(&ico[off..off + 12]);
                    grp.extend_from_slice(&id.to_le_bytes());
                }
                push_resource(&mut res, 14, 1, &grp);
            }
        }
    }

    // Embed app.manifest (RT_MANIFEST = 24, ID = 1)
    if let Ok(xml) = fs::read(&xml_path) {
        push_resource(&mut res, 24, 1, &xml);
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res_path = out_dir.join("cat_cursor.res");
    fs::write(&res_path, &res).expect("write cat_cursor.res");
    println!(
        "cargo:rustc-link-arg-bin=CatCursorHomeRust={}",
        res_path.display()
    );
}
