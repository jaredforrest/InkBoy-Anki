//! Build the native compiler's symbol declarations and static checks.
//! None of these declarations generates executable firmware instructions.
use super::Probe;
use std::fmt::{Display, Write};
impl Probe {
    // Symbol size encodes value+1, preserving zero without target execution.
    pub(super) fn symbol(&mut self, name: &str, expr: &str) {
        assert!(!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        writeln!(
            self.0,
            "const unsigned char inkboy_abi_{name}[({expr}) + 1] = {{0}};"
        )
        .unwrap();
    }
    pub(super) fn offset(&mut self, name: &str, ty: &str, member: &str) {
        self.symbol(name, &format!("offsetof({ty}, {member})"));
    }
    pub(super) fn require(&mut self, condition: &str) {
        writeln!(
            self.0,
            "_Static_assert({condition}, \"ABI check failed: {condition}\");"
        )
        .unwrap();
    }
    pub(super) fn expect(&mut self, expr: &str, value: impl Display) {
        self.require(&format!("({expr}) == ({value})"));
    }
    pub(super) fn signature(&mut self, function: &str, result: &str, args: &str) {
        let expected = format!("{result} (*)({args})");
        self.require(&format!(
            "__builtin_types_compatible_p(__typeof__(&{function}), {expected})"
        ));
    }
    pub(super) fn builtin(&mut self, name: &str, result: &str, arg: &str) {
        writeln!(
            self.0,
            "static {result} (*const check_{name})({arg}) __attribute__((unused)) = {name};"
        )
        .unwrap();
    }
    pub(super) fn section(&mut self, name: &str, ty: &str, initial: &str) {
        let section = format!("section(\".inkboy_{name}\")");
        writeln!(
            self.0,
            "const {ty} {name}_defaults __attribute__(({section})) = {initial};"
        )
        .unwrap();
    }
}
