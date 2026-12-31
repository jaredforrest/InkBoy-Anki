//! Build the native compiler's symbol declarations and static checks.
//! None of these declarations generates executable firmware instructions.
use super::Probe;
use std::fmt::Display;
impl Probe {
    // Symbol size encodes value+1, preserving zero without target execution.
    pub(super) fn symbol(&mut self, name: &str, expr: &str) {
        assert!(!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        self.0.push_str(&format!(
            "const unsigned char inkboy_abi_{name}[({expr}) + 1] = {{0}};\n"
        ));
    }
    pub(super) fn offset(&mut self, name: &str, ty: &str, member: &str) {
        self.symbol(name, &format!("offsetof({ty}, {member})"));
    }
    pub(super) fn require(&mut self, condition: &str) {
        self.0.push_str(&format!(
            "_Static_assert({condition}, \"ABI check failed: {condition}\");\n"
        ));
    }
    pub(super) fn require_equal(&mut self, expr: &str, value: impl Display) {
        self.require(&format!("({expr}) == ({value})"));
    }
    pub(super) fn signature(&mut self, function: &str, result: &str, args: &str) {
        let expected = format!("{result} (*)({args})");
        self.require(&format!(
            "__builtin_types_compatible_p(__typeof__(&{function}), {expected})"
        ));
    }
    pub(super) fn builtin(&mut self, name: &str, result: &str, arg: &str) {
        self.0.push_str(&format!(
            "static {result} (*const check_{name})({arg}) __attribute__((unused)) = {name};\n"
        ));
    }
    pub(super) fn section(&mut self, name: &str, ty: &str, initial: &str) {
        let section = format!("section(\".inkboy_{name}\")");
        self.0.push_str(&format!(
            "const {ty} {name}_defaults __attribute__(({section})) = {initial};\n"
        ));
    }
}
