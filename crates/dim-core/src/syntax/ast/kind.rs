//! Jenis elemen, keyword, dan aturan nesting (SPEC §6.1, §7.2, §13).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Person,
    System,
    Container,
    Component,
    Endpoint,
    Module,
    Function,
    Class,
    Interface,
    Method,
    Constructor,
    Record,
    Enum,
    Union,
    Alias,
    Environment,
    Node,
    Infra,
    /// `deploy <id> <container>`: tidak dibaca sebagai elemen oleh parser ([`crate::ast::Stmt::Deploy`]), tapi analyzer dan
    /// selector `style kind` memperlakukannya sebagai elemen deployment.
    Deploy,
}

impl Kind {
    pub const ALL: [Kind; 18] = [
        Kind::Person,
        Kind::System,
        Kind::Container,
        Kind::Component,
        Kind::Endpoint,
        Kind::Module,
        Kind::Function,
        Kind::Class,
        Kind::Interface,
        Kind::Method,
        Kind::Constructor,
        Kind::Record,
        Kind::Enum,
        Kind::Union,
        Kind::Alias,
        Kind::Environment,
        Kind::Node,
        Kind::Infra,
    ];

    pub fn from_keyword(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Person => "person",
            Kind::System => "system",
            Kind::Container => "container",
            Kind::Component => "component",
            Kind::Endpoint => "endpoint",
            Kind::Module => "module",
            Kind::Function => "function",
            Kind::Class => "class",
            Kind::Interface => "interface",
            Kind::Method => "method",
            Kind::Constructor => "constructor",
            Kind::Record => "record",
            Kind::Enum => "enum",
            Kind::Union => "union",
            Kind::Alias => "alias",
            Kind::Environment => "environment",
            Kind::Node => "node",
            Kind::Infra => "infra",
            Kind::Deploy => "deploy",
        }
    }

    /// Unit kode (SPEC §7.2).
    pub fn is_code(self) -> bool {
        matches!(
            self,
            Kind::Module
                | Kind::Function
                | Kind::Class
                | Kind::Interface
                | Kind::Method
                | Kind::Constructor
                | Kind::Record
                | Kind::Enum
                | Kind::Union
                | Kind::Alias
        )
    }

    /// Tipe data, boleh di paradigma mana pun (SPEC §7.1).
    pub fn is_data_type(self) -> bool {
        matches!(self, Kind::Record | Kind::Enum | Kind::Union | Kind::Alias)
    }

    /// Tipe bernama yang bisa dirujuk dari ekspresi tipe (SPEC §8.4).
    pub fn is_named_type(self) -> bool {
        self.is_data_type() || matches!(self, Kind::Class | Kind::Interface)
    }

    pub fn is_deployment(self) -> bool {
        matches!(self, Kind::Environment | Kind::Node | Kind::Infra | Kind::Deploy)
    }

    /// Semua kind yang diterima selector `style kind` (SPEC §5.6).
    pub fn styleable(word: &str) -> Option<Kind> {
        if word == "deploy" {
            Some(Kind::Deploy)
        } else {
            Kind::from_keyword(word)
        }
    }

    /// Kind yang boleh menjadi induk langsung (SPEC §6.1, §7.2, §13). Kosong untuk kind tingkat atas.
    pub fn parents(self) -> &'static [Kind] {
        use Kind::*;
        match self {
            Person | System | Environment => &[],
            Container => &[System],
            Component => &[Container, Component],
            Endpoint => &[Component],
            Module | Function | Class | Interface => &[Component, Module],
            Method => &[Class, Interface],
            Constructor => &[Class],
            Record | Enum | Union | Alias => &[Component, Module, Class],
            Node => &[Environment, Node],
            Infra | Deploy => &[Node],
        }
    }

    /// Kind elemen di level C4 (bukan level kode atau deployment).
    pub fn is_software(self) -> bool {
        matches!(
            self,
            Kind::Person | Kind::System | Kind::Container | Kind::Component | Kind::Endpoint
        )
    }
}
