//! ELF → `.bin`: surowy obraz pamięci, taki jak `objcopy -O binary`.
//!
//! Bierzemy sekcje, które trafiają do pamięci (flaga `SHF_ALLOC`: kod, stałe, dane),
//! i układamy je w jednym pliku od najniższego adresu. Przerwy między nimi wypełniamy zerami.
//! Pomijamy nagłówki ELF (nie są częścią programu) i sekcje bez zawartości w pliku (`.bss`) —
//! program uruchamiający `.bin` sam czyści tę pamięć.

use std::path::Path;

/// Informacje o zapisanym obrazie.
#[derive(Debug, Clone, Copy)]
pub struct BinImage {
    /// Adres, pod który trzeba wczytać pierwszy bajt pliku.
    pub load_address: u64,
    /// Adres punktu wejścia (`_start`).
    pub entry: u64,
    pub size: u64,
}

/// Sekcja zajmuje pamięć w czasie działania.
const SHF_ALLOC: u64 = 2;
/// Sekcja bez zawartości w pliku (`.bss`).
const SHT_NOBITS: u32 = 8;

pub fn elf_to_bin(elf_path: &Path, bin_path: &Path) -> Result<BinImage, String> {
    let data = std::fs::read(elf_path)
        .map_err(|error| format!("cannot read `{}`: {error}", elf_path.display()))?;
    let elf = Elf::parse(&data)?;

    let sections: Vec<Section> = elf
        .sections()?
        .into_iter()
        .filter(|section| {
            section.flags & SHF_ALLOC != 0 && section.kind != SHT_NOBITS && section.size > 0
        })
        .collect();
    let Some(load_address) = sections.iter().map(|section| section.address).min() else {
        return Err("the ELF file has no sections to put in the image".to_string());
    };
    let end = sections
        .iter()
        .map(|section| section.address + section.size)
        .max()
        .unwrap_or(load_address);

    let mut image = vec![0u8; (end - load_address) as usize];
    for section in &sections {
        let source = data
            .get(section.offset as usize..(section.offset + section.size) as usize)
            .ok_or("a section points outside the ELF file")?;
        let start = (section.address - load_address) as usize;
        image[start..start + source.len()].copy_from_slice(source);
    }

    std::fs::write(bin_path, &image)
        .map_err(|error| format!("cannot write `{}`: {error}", bin_path.display()))?;
    Ok(BinImage {
        load_address,
        entry: elf.entry,
        size: image.len() as u64,
    })
}

struct Section {
    kind: u32,
    flags: u64,
    /// Adres w pamięci.
    address: u64,
    /// Położenie zawartości w pliku.
    offset: u64,
    size: u64,
}

/// Minimalny czytnik nagłówków ELF (32- i 64-bitowy, little/big endian).
struct Elf<'a> {
    data: &'a [u8],
    is_64: bool,
    little_endian: bool,
    entry: u64,
    section_headers: u64,
    section_header_size: u64,
    section_header_count: u64,
}

impl<'a> Elf<'a> {
    fn parse(data: &'a [u8]) -> Result<Self, String> {
        if data.len() < 52 || &data[0..4] != b"\x7fELF" {
            return Err("not an ELF file".to_string());
        }
        let is_64 = match data[4] {
            1 => false,
            2 => true,
            _ => return Err("unknown ELF class".to_string()),
        };
        let little_endian = data[5] == 1;
        let mut elf = Elf {
            data,
            is_64,
            little_endian,
            entry: 0,
            section_headers: 0,
            section_header_size: 0,
            section_header_count: 0,
        };
        if is_64 {
            elf.entry = elf.read(24, 8)?;
            elf.section_headers = elf.read(40, 8)?;
            elf.section_header_size = elf.read(58, 2)?;
            elf.section_header_count = elf.read(60, 2)?;
        } else {
            elf.entry = elf.read(24, 4)?;
            elf.section_headers = elf.read(32, 4)?;
            elf.section_header_size = elf.read(46, 2)?;
            elf.section_header_count = elf.read(48, 2)?;
        }
        Ok(elf)
    }

    fn sections(&self) -> Result<Vec<Section>, String> {
        (0..self.section_header_count)
            .map(|index| {
                let base = self.section_headers + index * self.section_header_size;
                // Układ pól różni się między ELF32 i ELF64.
                if self.is_64 {
                    Ok(Section {
                        kind: self.read(base + 4, 4)? as u32,
                        flags: self.read(base + 8, 8)?,
                        address: self.read(base + 16, 8)?,
                        offset: self.read(base + 24, 8)?,
                        size: self.read(base + 32, 8)?,
                    })
                } else {
                    Ok(Section {
                        kind: self.read(base + 4, 4)? as u32,
                        flags: self.read(base + 8, 4)?,
                        address: self.read(base + 12, 4)?,
                        offset: self.read(base + 16, 4)?,
                        size: self.read(base + 20, 4)?,
                    })
                }
            })
            .collect()
    }

    /// Liczba bez znaku o długości `size` bajtów spod `offset`.
    fn read(&self, offset: u64, size: usize) -> Result<u64, String> {
        let bytes = self
            .data
            .get(offset as usize..offset as usize + size)
            .ok_or("truncated ELF file")?;
        let mut value = 0u64;
        for (index, &byte) in bytes.iter().enumerate() {
            let shift = if self.little_endian {
                index
            } else {
                size - 1 - index
            };
            value |= u64::from(byte) << (8 * shift);
        }
        Ok(value)
    }
}
