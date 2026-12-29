use lattice_wasm::{PolicyError, WasmPolicy};

#[test]
fn public_policy_requires_abi_exports_and_returns_only_one() {
    let bytes = wat::parse_str(
        r#"(module (memory (export "memory") 1)
        (func (export "lattice_alloc") (param i32) (result i32) i32.const 0)
        (func (export "check") (param i32 i32) (result i32) local.get 0 i32.load8_u))"#,
    )
    .unwrap();
    let policy = WasmPolicy::new(&bytes, 1, "check").unwrap();
    assert!(policy.evaluate(&[1]).unwrap());
    assert!(!policy.evaluate(&[2]).unwrap());
    assert!(matches!(
        WasmPolicy::new(&[], 2, "check"),
        Err(PolicyError::UnsupportedAbi(2))
    ));
    assert!(WasmPolicy::new(&bytes, 1, "absent").is_err());
}

#[test]
fn imports_and_trapping_start_never_become_validated_policies() {
    let imported = wat::parse_str(r#"(module (import "host" "f" (func)))"#).unwrap();
    assert!(WasmPolicy::new(&imported, 1, "check").is_err());
    let trapped = wat::parse_str(r#"(module (func $start unreachable) (start $start))"#).unwrap();
    assert!(WasmPolicy::new(&trapped, 1, "check").is_err());
}

/// Every node must reach the same verdict, so a policy has to mean what the
/// WebAssembly specification says it does. An engine once got these wrong.
#[test]
fn values_on_the_stack_survive_the_control_flow_around_them() {
    for (name, function, call) in [
        (
            "an if without an else leaves its parameter alone",
            "(func $f (param $a i32) (param $b i32) (result i32)
               (local.get $a) (local.get $b)
               (if (param i32) (result i32)
                 (then (local.set $a (i32.add (local.get $b) (i32.const 100))))))",
            "(i32.and
               (i32.eq (call $f (i32.const 42) (i32.const 0)) (i32.const 42))
               (i32.eq (call $f (i32.const 7) (i32.const 1)) (i32.const 7)))",
        ),
        (
            "a loop's parameter does not overwrite what was teed before it",
            "(func $f (param $x i64) (param $y i32) (result i64) (local $l i64)
               (local.tee $l (i64.add (local.get $x) (i64.const 1)))
               (local.get $y)
               (loop (param i32) (drop)))",
            "(i64.eq (call $f (i64.const 41) (i32.const 7)) (i64.const 42))",
        ),
        (
            "a table of branches carries its values past one it drops",
            "(func $clobber (param i64 i64 i64))
             (func $g (param $i i32) (result i64 i64)
               (call $clobber (i64.const -1) (i64.const -1) (i64.const -1))
               (block (result i64 i64)
                 (i32.const 7) (i64.const 0x1111) (i64.const 0x2222)
                 (br_table 0 1 0 (local.get $i))))
             (func $f (param $i i32) (result i32) (local $a i64) (local $b i64)
               (call $g (local.get $i)) (local.set $b) (local.set $a)
               (i32.and (i64.eq (local.get $a) (i64.const 0x1111))
                        (i64.eq (local.get $b) (i64.const 0x2222))))",
            "(i32.and (call $f (i32.const 0))
               (i32.and (call $f (i32.const 1)) (call $f (i32.const 2))))",
        ),
    ] {
        let module = format!(
            r#"(module (memory (export "memory") 1) {function}
            (func (export "lattice_alloc") (param i32) (result i32) i32.const 0)
            (func (export "check") (param i32 i32) (result i32) {call}))"#
        );
        let policy = WasmPolicy::new(&wat::parse_str(module).expect(name), 1, "check").expect(name);
        assert!(policy.evaluate(&[1, 1]).expect(name), "{name}");
    }
}
