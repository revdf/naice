//! C ABI bridge — maps `c.<module>.<fn>` paths to libc / libm symbols.

/// Types exposed across the C boundary (mapped to LLVM by codegen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeType {
    /// C `int` → LLVM i32 (widened to nAIce `Int` / i64 on return).
    CInt,
    /// C `long` / nAIce `Int` → LLVM i64.
    Int,
    /// C `double` / nAIce `Float` → LLVM double.
    Float,
    /// C `char*` / nAIce `String` → LLVM ptr.
    Str,
    /// C `void`.
    Void,
}

/// Declares an external C function reachable as `c.<module>.<name>(…)`.
#[derive(Debug, Clone, Copy)]
pub struct CFunction {
    /// Path segments after the language root, e.g. `["math", "sqrt"]` for `c.math.sqrt`.
    pub module_path: &'static [&'static str],
    /// Symbol name in the C ABI (`sqrt`, `puts`, …).
    pub c_name: &'static str,
    pub params: &'static [BridgeType],
    pub ret: BridgeType,
    /// Extra linker libs besides libc (e.g. `"m"` for libm).
    pub link_lib: Option<&'static str>,
}

/// Catalog of supported C externals.
pub static C_FUNCTIONS: &[CFunction] = &[
    // --- c.math (libm) ---
    CFunction {
        module_path: &["math", "sqrt"],
        c_name: "sqrt",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "sin"],
        c_name: "sin",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "cos"],
        c_name: "cos",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "tan"],
        c_name: "tan",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "log"],
        c_name: "log",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "exp"],
        c_name: "exp",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "fabs"],
        c_name: "fabs",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "floor"],
        c_name: "floor",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "ceil"],
        c_name: "ceil",
        params: &[BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    CFunction {
        module_path: &["math", "pow"],
        c_name: "pow",
        params: &[BridgeType::Float, BridgeType::Float],
        ret: BridgeType::Float,
        link_lib: Some("m"),
    },
    // --- c.stdio (libc) ---
    CFunction {
        module_path: &["stdio", "puts"],
        c_name: "puts",
        params: &[BridgeType::Str],
        ret: BridgeType::CInt,
        link_lib: None,
    },
    CFunction {
        module_path: &["stdio", "putchar"],
        c_name: "putchar",
        params: &[BridgeType::CInt],
        ret: BridgeType::CInt,
        link_lib: None,
    },
];

/// Look up `c.<module>.<fn>` given path segments **without** the leading `"c"`.
///
/// Example: `lookup_c_function(&["math", "sqrt"])`.
pub fn lookup_c_function(path: &[&str]) -> Option<&'static CFunction> {
    C_FUNCTIONS.iter().find(|f| {
        f.module_path.len() == path.len() && f.module_path.iter().zip(path).all(|(a, b)| a == b)
    })
}

/// True if `module` is a known C module (`math`, `stdio`, …).
pub fn is_known_c_module(module: &str) -> bool {
    C_FUNCTIONS
        .iter()
        .any(|f| f.module_path.first() == Some(&module))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_sqrt() {
        let f = lookup_c_function(&["math", "sqrt"]).expect("sqrt");
        assert_eq!(f.c_name, "sqrt");
        assert_eq!(f.params, &[BridgeType::Float]);
        assert_eq!(f.ret, BridgeType::Float);
        assert_eq!(f.link_lib, Some("m"));
    }

    #[test]
    fn lookup_puts() {
        let f = lookup_c_function(&["stdio", "puts"]).expect("puts");
        assert_eq!(f.c_name, "puts");
        assert_eq!(f.params, &[BridgeType::Str]);
    }

    #[test]
    fn lookup_unknown_is_none() {
        assert!(lookup_c_function(&["math", "nope"]).is_none());
    }

    #[test]
    fn known_modules() {
        assert!(is_known_c_module("math"));
        assert!(is_known_c_module("stdio"));
        assert!(!is_known_c_module("python"));
    }
}
