//! Python bridge via PyO3 (CPython embutido).
//!
//! Codegen chama a API C estável exportada por este crate (`cdylib`):
//! `naice_py_call_nf64(module, func, n, args) -> f64`.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_ulong};
use std::sync::Once;

use pyo3::prelude::*;
use pyo3::types::PyTuple;

static INIT: Once = Once::new();

fn ensure_interpreter() {
    INIT.call_once(|| {
        // `auto-initialize` garante o interpretador na primeira aquisição da GIL.
        // Este Once só documenta a intenção de init único / reuso entre chamadas.
    });
}

/// Importa `module`, chama `func(*args)` e extrai o resultado como `f64`.
pub fn call_float(module: &str, func: &str, args: &[f64]) -> Result<f64, String> {
    ensure_interpreter();
    Python::attach(|py| {
        let mod_obj = py
            .import(module)
            .map_err(|e| format!("import '{module}' falhou: {e}"))?;
        let callable = mod_obj
            .getattr(func)
            .map_err(|e| format!("atributo '{module}.{func}' não encontrado: {e}"))?;
        let py_args = PyTuple::new(py, args)
            .map_err(|e| format!("args para '{module}.{func}' inválidos: {e}"))?;
        let result = callable
            .call1(py_args)
            .map_err(|e| format!("chamada '{module}.{func}' falhou: {e}"))?;
        result
            .extract::<f64>()
            .map_err(|e| format!("retorno de '{module}.{func}' não é Float: {e}"))
    })
}

/// Variante que aceita inteiros (convertidos para f64 antes da chamada).
pub fn call_float_from_mixed(module: &str, func: &str, args: &[f64]) -> Result<f64, String> {
    call_float(module, func, args)
}

fn cstr<'a>(ptr: *const c_char, label: &str) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err(format!("{label} nulo"));
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|e| format!("{label} inválido: {e}"))
}

/// API C consumida pelo IR LLVM gerado pelo `naice-codegen`.
///
/// # Safety
/// `module` e `func` devem ser C strings válidas; `args` deve apontar para
/// pelo menos `n` doubles se `n > 0`.
#[no_mangle]
pub unsafe extern "C" fn naice_py_call_nf64(
    module: *const c_char,
    func: *const c_char,
    n: c_ulong,
    args: *const f64,
) -> f64 {
    let result = std::panic::catch_unwind(|| {
        let module = cstr(module, "module")?;
        let func = cstr(func, "func")?;
        let n = n as usize;
        let slice: &[f64] = if n == 0 {
            &[]
        } else {
            if args.is_null() {
                return Err("args nulo".into());
            }
            std::slice::from_raw_parts(args, n)
        };
        call_float(module, func, slice)
    });

    match result {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            eprintln!("[naice-bridge/python] {e}");
            f64::NAN
        }
        Err(_) => {
            eprintln!("[naice-bridge/python] panic na ponte PyO3");
            f64::NAN
        }
    }
}

/// Helper para testes / tooling: garante que o módulo importa.
pub fn probe_module(module: &str) -> Result<(), String> {
    ensure_interpreter();
    Python::attach(|py| {
        py.import(module)
            .map(|_| ())
            .map_err(|e| format!("import '{module}' falhou: {e}"))
    })
}

/// Expõe um símbolo C auxiliar (útil para verificar linkagem do cdylib).
#[no_mangle]
pub extern "C" fn naice_py_version() -> *const c_char {
    static VER: Once = Once::new();
    static mut PTR: *const c_char = std::ptr::null();
    VER.call_once(|| {
        let s = CString::new(env!("CARGO_PKG_VERSION")).expect("version");
        unsafe {
            PTR = s.into_raw();
        }
    });
    unsafe { PTR }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_sqrt_via_pyo3() {
        let v = call_float("math", "sqrt", &[144.0]).expect("sqrt");
        assert!((v - 12.0).abs() < 1e-9, "got {v}");
    }

    #[test]
    fn math_pow_via_pyo3() {
        let v = call_float("math", "pow", &[2.0, 10.0]).expect("pow");
        assert!((v - 1024.0).abs() < 1e-9, "got {v}");
    }

    #[test]
    fn probe_math_module() {
        probe_module("math").expect("math");
    }

    #[test]
    fn c_abi_sqrt() {
        let module = CString::new("math").unwrap();
        let func = CString::new("sqrt").unwrap();
        let args = [144.0_f64];
        let v = unsafe { naice_py_call_nf64(module.as_ptr(), func.as_ptr(), 1, args.as_ptr()) };
        assert!((v - 12.0).abs() < 1e-9, "got {v}");
    }
}
