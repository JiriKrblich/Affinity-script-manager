//! Read-only importer for non-module Affinity 3 playground exports.
use serde::{Deserialize, Serialize};
use std::io::Read;

pub const MAX_ARCHIVE: usize = 16 * 1024 * 1024;
const MAX_PAYLOAD: usize = 32 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct Archive {
    pub category: String,
    pub scripts: Vec<Script>,
}
#[derive(Debug, Serialize)]
pub struct Script {
    pub name: String,
    pub description: String,
    pub code: String,
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
    fn expect(&mut self, tag: &[u8]) -> Option<()> {
        (self.take(tag.len())? == tag).then_some(())
    }
    fn number(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn offset(&mut self) -> Option<usize> {
        u64::from_le_bytes(self.take(8)?.try_into().ok()?)
            .try_into()
            .ok()
    }
    fn field(&mut self, tag: &[u8]) -> Option<&'a str> {
        self.expect(tag)?;
        let n = self.number()?;
        std::str::from_utf8(self.take(n)?).ok()
    }
}

fn unpack(input: &[u8], collection: bool) -> Option<Vec<u8>> {
    if input.len() > MAX_ARCHIVE {
        return None;
    }
    let mut file = Reader(input);
    file.expect(b"\x00\xffKA\x0c\x00\x00\x00")?;
    file.expect(if collection { b"rArB#Inf" } else { b"prcS#Inf" })?;
    let offset = file.offset()?;
    if offset < 80 {
        return None;
    }
    let mut table = Reader(input.get(offset..)?);
    table.expect(b"#FT4")?;
    table.take(60)?;
    let start = table.offset()?;
    let size = table.offset()?;
    let packed = table.offset()?;
    let crc = table.number()?;
    table.take(9)?;
    let name = if collection {
        "Scripts.dat"
    } else {
        "Script.dat"
    };
    table.expect(&(name.len() as u16).to_le_bytes())?;
    table.expect(name.as_bytes())?;
    if !table.0.is_empty()
        || start < 72
        || start.checked_add(8)?.checked_add(packed)? != offset
        || !(1..=MAX_PAYLOAD).contains(&size)
    {
        return None;
    }
    let mut frame = Reader(input.get(start..offset)?);
    frame.expect(b"#Fil")?;
    let payload = frame.take(packed)?;
    frame.expect(&[255; 4])?;
    let mut decoder = zstd::stream::read::Decoder::with_buffer(payload).ok()?;
    decoder.window_log_max(25).ok()?;
    let mut data = Vec::new();
    decoder.take(size as u64 + 1).read_to_end(&mut data).ok()?;
    (data.len() == size && crc32fast::hash(&data) as usize == crc).then_some(data)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    as_module: bool,
    code: String,
}

pub fn decode(input: &[u8], collection: bool) -> Option<Archive> {
    let data = unpack(input, collection)?;
    let mut r = Reader(&data);
    r.expect(b"\x00\xffKS\x02\x00")?;
    r.expect(if collection { b"VurB" } else { b"prcS" })?;
    r.take(6)?;
    let category = if collection { r.field(b"+NCPB")? } else { "" };
    r.expect(if collection { b"\xb1VurB" } else { b"1prcS" })?;
    let count = r.number()?;
    if !(1..=1000).contains(&count) || (!collection && count != 1) {
        return None;
    }
    let mut scripts = Vec::with_capacity(count);
    for i in 0..count {
        r.expect(&[collection as u8])?;
        if collection && r.number()? != i {
            return None;
        }
        r.expect(&[(i != 0) as u8])?;
        r.expect(b"tpcS")?;
        if i == 0 {
            r.expect(&[3, 0, 0, 2])?;
        }
        let config: Config = serde_json::from_str(r.field(b"+gfnC")?).ok()?;
        if config.as_module
            || config.code.trim().is_empty()
            || r.field(b"+ngnE")? != "com.canva.affinity.scriptengine.playground"
        {
            return None;
        }
        let description = r.field(b"+cseD")?;
        let name = r.field(b"+ltit")?.trim();
        if name.is_empty() || name.contains('\0') {
            return None;
        }
        r.expect(b"\x04mreP")?;
        r.take(8)?;
        r.expect(b")rTnU")?;
        r.take(1)?;
        r.expect(b"\x17diuU")?;
        r.take(16)?;
        r.expect(&[0])?;
        scripts.push(Script {
            name: name.into(),
            description: description.into(),
            code: config.code,
        });
    }
    if collection {
        r.expect(b"\xabNurB")?;
        let size = r.number()?;
        if r.number()? != count {
            return None;
        }
        r.take(size)?;
    }
    r.expect(&[0])?;
    r.0.is_empty().then(|| Archive {
        category: category.into(),
        scripts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const SINGLE: &[u8] = include_bytes!("../tests/fixtures/single.afscript");
    #[test]
    fn unicode_source_is_data() {
        let arc = decode(SINGLE, false).unwrap();
        assert!(arc.category.is_empty());
        assert_eq!(arc.scripts.len(), 1);
        let s = &arc.scripts[0];
        assert_eq!(s.name, "Příliš žlutý");
        assert_eq!(s.description, "文字");
        assert_eq!(s.code, r#"throw Error("+ltit +gfnC");"#);
    }
    #[test]
    fn ordered_collection() {
        let arc = decode(
            include_bytes!("../tests/fixtures/collection.afscripts"),
            true,
        )
        .unwrap();
        assert_eq!(arc.category, "Ukázky");
        assert_eq!(arc.scripts.len(), 2);
        let first = decode(SINGLE, false).unwrap().scripts.remove(0);
        assert_eq!(arc.scripts[0].name, first.name);
        assert_eq!(arc.scripts[0].description, first.description);
        assert_eq!(arc.scripts[0].code, first.code);
        assert_eq!(arc.scripts[1].name, "Hello");
        assert!(arc.scripts[1].description.is_empty());
        assert_eq!(arc.scripts[1].code, "// 🍎\ntrue;");
    }
    #[test]
    fn reject_invalid() {
        for n in 0..SINGLE.len() {
            assert!(decode(&SINGLE[..n], false).is_none());
        }
        assert!(decode(SINGLE, true).is_none());
        assert!(decode(include_bytes!("../tests/fixtures/module.afscript"), false).is_none());
        assert!(decode(&vec![0; MAX_ARCHIVE + 1], false).is_none());
        let offset = u64::from_le_bytes(SINGLE[16..24].try_into().unwrap()) as usize;
        for i in [0, 16, 76, offset + 88, offset + 75, offset + 71] {
            let mut bad = SINGLE.to_vec();
            bad[i] ^= 255;
            assert!(decode(&bad, false).is_none());
        }
    }
    #[test]
    #[ignore = "set ASM_SAMPLE_DIR to a directory with both original Affinity examples"]
    fn original_exports() {
        let root = std::path::PathBuf::from(std::env::var_os("ASM_SAMPLE_DIR").unwrap());
        for (file, multiple) in [
            ("Export JPEG with File Size Limit.afscript", false),
            ("Examples.afscripts", true),
        ] {
            let arc = decode(&std::fs::read(root.join(file)).unwrap(), multiple).unwrap();
            assert_eq!(arc.scripts.len() > 1, multiple);
        }
    }
}
