//! Deterministic uncompressed ZIP for Binder source archives and DOCX parts.
//! Callers supply unique relative paths. Keep UTF-8 names and a fixed DOS date.
#[derive(Default)]
pub struct Store {
    data: Vec<u8>,
    directory: Vec<u8>,
    count: u16,
}
impl Store {
    pub fn add(&mut self, name: &str, data: &[u8]) -> std::io::Result<()> {
        // Reserve both record headers, their names and the end record before
        // mutating the archive. Neither writer produces ZIP64 records.
        let size = self.data.len() as u64
            + self.directory.len() as u64
            + 30
            + 46
            + 22
            + 2 * name.len() as u64
            + data.len() as u64;
        if name.len() > u16::MAX as usize || self.count >= u16::MAX - 1 || size >= u32::MAX as u64 {
            return Err(std::io::Error::other("File exceeds ZIP format limits."));
        }
        let name = name.as_bytes();
        let start = self.data.len() as u32;
        let mut fields = Vec::new();
        for n in [20u16, 0x800, 0, 0, 33] {
            fields.extend(n.to_le_bytes());
        }
        for n in [crc32fast::hash(data), data.len() as u32, data.len() as u32] {
            fields.extend(n.to_le_bytes());
        }
        fields.extend((name.len() as u16).to_le_bytes());
        fields.extend([0; 2]);
        self.data.extend(b"PK\x03\x04");
        self.data.extend(&fields);
        self.data.extend(name);
        self.data.extend(data);
        self.directory.extend(b"PK\x01\x02");
        self.directory.extend(20u16.to_le_bytes());
        self.directory.extend(fields);
        self.directory.extend([0; 10]);
        self.directory.extend(start.to_le_bytes());
        self.directory.extend(name);
        self.count += 1;
        Ok(())
    }
    pub fn finish(mut self) -> Vec<u8> {
        let start = self.data.len() as u32;
        self.data.extend(&self.directory);
        self.data.extend(b"PK\x05\x06");
        self.data.extend([0; 4]);
        self.data.extend(self.count.to_le_bytes());
        self.data.extend(self.count.to_le_bytes());
        self.data
            .extend((self.directory.len() as u32).to_le_bytes());
        self.data.extend(start.to_le_bytes());
        self.data.extend([0; 2]);
        self.data
    }
}

#[test]
fn overlong_name_leaves_the_archive_intact() {
    let mut store = Store::default();
    assert!(store.add(&"ø".repeat(32768), b"").is_err());
    store.add("a.md", b"abc").unwrap();
    let mut expected = Store::default();
    expected.add("a.md", b"abc").unwrap();
    assert_eq!(store.finish(), expected.finish());
}
