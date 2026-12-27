use object::{
    Architecture, BinaryFormat, Endianness, RelocationFlags, SectionKind,
    write::{Object, Relocation},
};
use std::{env, fs, path::PathBuf};

// A single .rsrc section avoids requiring a separate Windows SDK or windres on GNU.
fn embed_icon() -> Result<(), Box<dyn std::error::Error>> {
    const ICO: &[u8] = include_bytes!("assets/Dadoro.ico");
    let n = u16::from_le_bytes([ICO[4], ICO[5]]) as usize;
    let mut group = ICO[..6].to_vec();
    let mut icons = Vec::new();
    for i in 0..n {
        let e = &ICO[6 + 16 * i..][..16];
        group.extend_from_slice(&e[..12]);
        group.extend_from_slice(&(i as u16 + 1).to_le_bytes());
        let length = u32::from_le_bytes(e[8..12].try_into()?) as usize;
        let start = u32::from_le_bytes(e[12..16].try_into()?) as usize;
        icons.push(&ICO[start..start + length]);
    }
    icons.push(&group);
    let mut obj = Object::new(BinaryFormat::Coff, Architecture::X86_64, Endianness::Little);
    let section = obj.add_section(Vec::new(), b".rsrc".to_vec(), SectionKind::ReadOnlyData);
    let symbol = obj.section_symbol(section);
    let types = [32, 32 + 16 + 8 * n];
    let languages = types[1] + 24;
    let data = languages + 24 * (n + 1);
    let mut buf = vec![0; data + 16 * (n + 1)];
    fn put(b: &mut [u8], i: usize, v: usize) {
        b[i..i + 4].copy_from_slice(&(v as u32).to_le_bytes())
    }
    const DIR: usize = 1 << 31;
    put(&mut buf, 12, 2 << 16);
    for (i, t) in types.into_iter().enumerate() {
        put(&mut buf, 16 + i * 8, [3, 14][i]);
        put(&mut buf, 20 + i * 8, DIR + t);
        let count = if i == 0 { n } else { 1 };
        put(&mut buf, t + 12, count << 16);
        for j in 0..count {
            put(&mut buf, t + 16 + j * 8, j + 1);
            put(&mut buf, t + 20 + j * 8, DIR + languages + (j + i * n) * 24);
        }
    }
    for (i, bytes) in icons.into_iter().enumerate() {
        let entry = data + i * 16;
        put(&mut buf, languages + i * 24 + 12, 1 << 16);
        put(&mut buf, languages + i * 24 + 20, entry);
        let offset = buf.len();
        put(&mut buf, entry, offset);
        put(&mut buf, entry + 4, bytes.len());
        buf.extend_from_slice(bytes);
        buf.resize(buf.len().next_multiple_of(4), 0);
    }
    obj.append_section_data(section, &buf, 4);
    for i in 0..=n {
        obj.add_relocation(
            section,
            Relocation {
                offset: (data + i * 16) as u64,
                symbol,
                addend: 0,
                flags: RelocationFlags::Coff {
                    typ: object::pe::IMAGE_REL_AMD64_ADDR32NB,
                },
            },
        )?;
    }
    let path = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?).join("icon.obj");
    fs::write(&path, obj.write()?)?;
    println!("cargo:rustc-link-arg={}", path.display());
    println!("cargo:rerun-if-changed=assets/Dadoro.ico");
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    embed_icon()?;
    slint_build::compile("ui/app.slint")?;
    Ok(())
}
