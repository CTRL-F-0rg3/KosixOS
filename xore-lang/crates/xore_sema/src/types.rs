//! Typy po analizie semantycznej.

use crate::hir::{EnumDef, EnumId, StructDef, StructId};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    Int(IntType),
    Float(FloatType),
    Bool,
    /// Znak Unicode (32 bity).
    Char,
    /// Napis: wskaźnik na bajty UTF-8 i długość.
    Str,
    Unit,
    /// Typ wyrażeń, które nie kończą się normalnie: `return`, `fail`, `break`, `continue`.
    /// Pasuje do każdego typu.
    Never,
    Struct(StructId),
    /// `enum Shape { Circle(f64), Empty }`
    Enum(EnumId),
    /// `[T; N]`
    Array(Box<Type>, u64),
    /// `[T]` — lista o zmiennej długości. Elementy leżą na stercie; lista jest ich właścicielem
    /// (przypisanie przenosi ją, a nie kopiuje; pamięć zwalnia się na końcu zasięgu).
    List(Box<Type>),
    /// `T?` — wartość albo `none`.
    Optional(Box<Type>),
    /// Wynik funkcji z `! Błąd`: wartość albo błąd. Trzeba go obsłużyć (`?`, `catch`, `where ... else`).
    Fallible(Box<Type>, Box<Type>),
    /// Typ nieznany z powodu wcześniejszego błędu. Pasuje do wszystkiego, żeby nie mnożyć komunikatów.
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IntType {
    pub bits: u32,
    pub signed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FloatType {
    F32,
    F64,
}

/// Szerokość `isize`/`usize`. Na razie zakładamy platformy 64-bitowe.
pub const POINTER_BITS: u32 = 64;

impl IntType {
    pub const I32: IntType = IntType {
        bits: 32,
        signed: true,
    };
    pub const I64: IntType = IntType {
        bits: 64,
        signed: true,
    };
    pub const U64: IntType = IntType {
        bits: 64,
        signed: false,
    };

    /// Największa wartość tego typu.
    pub fn max_value(self) -> u128 {
        let value_bits = if self.signed {
            self.bits - 1
        } else {
            self.bits
        };
        if value_bits == 128 {
            u128::MAX
        } else {
            (1u128 << value_bits) - 1
        }
    }

    /// Największa wartość bezwzględna liczby ujemnej (dla typów bez znaku: 0).
    pub fn max_negative(self) -> u128 {
        if self.signed {
            1u128 << (self.bits - 1)
        } else {
            0
        }
    }
}

impl Type {
    /// Typ wbudowany o podanej nazwie, np. `"i32"`.
    pub fn builtin(name: &str) -> Option<Type> {
        let int = |bits, signed| Some(Type::Int(IntType { bits, signed }));
        match name {
            "i8" => int(8, true),
            "i16" => int(16, true),
            "i32" => int(32, true),
            "i64" => int(64, true),
            "i128" => int(128, true),
            "isize" => int(POINTER_BITS, true),
            "u8" => int(8, false),
            "u16" => int(16, false),
            "u32" => int(32, false),
            "u64" => int(64, false),
            "u128" => int(128, false),
            "usize" => int(POINTER_BITS, false),
            "f32" => Some(Type::Float(FloatType::F32)),
            "f64" => Some(Type::Float(FloatType::F64)),
            "bool" => Some(Type::Bool),
            "char" => Some(Type::Char),
            "str" => Some(Type::Str),
            "unit" => Some(Type::Unit),
            _ => None,
        }
    }

    pub fn is_numeric(&self) -> bool {
        matches!(self, Type::Int(_) | Type::Float(_))
    }

    pub fn is_integer(&self) -> bool {
        matches!(self, Type::Int(_))
    }

    /// Czy wartość tego typu można przypisać tam, gdzie oczekiwany jest `expected`?
    /// Bez żadnych niejawnych konwersji — tylko `Never` i `Error` pasują do wszystkiego.
    pub fn fits(&self, expected: &Type) -> bool {
        self == expected
            || matches!(self, Type::Never | Type::Error)
            || matches!(expected, Type::Error)
    }

    /// Czy typ zawiera listę `[T]` (bezpośrednio albo w polu, wariancie, elemencie...)?
    /// Wartości takich typów mają właściciela: przypisanie je przenosi, a koniec zasięgu
    /// zwalnia ich pamięć. Wszystkie inne typy po prostu się kopiuje.
    pub fn is_owned(&self, structs: &[StructDef], enums: &[EnumDef]) -> bool {
        self.is_owned_inner(structs, enums, &mut Vec::new())
    }

    /// Czy wartości można porównać `==`? Wszystko poza wartościami z błędem (`T ! E`).
    pub fn is_comparable(&self, structs: &[StructDef], enums: &[EnumDef]) -> bool {
        self.is_comparable_inner(structs, enums, &mut Vec::new())
    }

    fn is_comparable_inner(
        &self,
        structs: &[StructDef],
        enums: &[EnumDef],
        visiting: &mut Vec<Type>,
    ) -> bool {
        // Typ, który zawiera sam siebie (przez listę): resztę sprawdza pierwsze odwiedzenie.
        if visiting.contains(self) {
            return true;
        }
        match self {
            Type::Fallible(..) | Type::Unit | Type::Never | Type::Error => false,
            Type::List(element) | Type::Array(element, _) | Type::Optional(element) => {
                element.is_comparable_inner(structs, enums, visiting)
            }
            Type::Struct(id) => {
                let Some(definition) = structs.get(*id) else {
                    return false;
                };
                visiting.push(self.clone());
                let comparable = definition
                    .fields
                    .iter()
                    .all(|field| field.ty.is_comparable_inner(structs, enums, visiting));
                visiting.pop();
                comparable
            }
            Type::Enum(id) => {
                let Some(definition) = enums.get(*id) else {
                    return false;
                };
                visiting.push(self.clone());
                let comparable = definition
                    .variants
                    .iter()
                    .flat_map(|variant| &variant.fields)
                    .all(|field| field.is_comparable_inner(structs, enums, visiting));
                visiting.pop();
                comparable
            }
            _ => true,
        }
    }

    fn is_owned_inner(
        &self,
        structs: &[StructDef],
        enums: &[EnumDef],
        visiting: &mut Vec<Type>,
    ) -> bool {
        // Typ, który zawiera sam siebie, może to robić tylko przez listę, a lista już jest "owned".
        if visiting.contains(self) {
            return false;
        }
        match self {
            Type::List(_) => true,
            Type::Array(element, _) | Type::Optional(element) => {
                element.is_owned_inner(structs, enums, visiting)
            }
            Type::Fallible(value, error) => {
                value.is_owned_inner(structs, enums, visiting)
                    || error.is_owned_inner(structs, enums, visiting)
            }
            Type::Struct(id) => {
                let Some(definition) = structs.get(*id) else {
                    return false;
                };
                visiting.push(self.clone());
                let owned = definition
                    .fields
                    .iter()
                    .any(|field| field.ty.is_owned_inner(structs, enums, visiting));
                visiting.pop();
                owned
            }
            Type::Enum(id) => {
                let Some(definition) = enums.get(*id) else {
                    return false;
                };
                visiting.push(self.clone());
                let owned = definition
                    .variants
                    .iter()
                    .flat_map(|variant| &variant.fields)
                    .any(|field| field.is_owned_inner(structs, enums, visiting));
                visiting.pop();
                owned
            }
            _ => false,
        }
    }
}
