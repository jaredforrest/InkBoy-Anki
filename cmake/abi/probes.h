#pragma once
/* Compile-only SDK introspection. nm reports each requested value as a symbol
 * size minus one, so zero is representable without executing target code. */
#define ABI(name, value) const unsigned char inkboy_abi_##name[(value) + 1] = {0}
#define CONSTANT(name) const unsigned char inkboy_abi_##name[(name) + 1] = {0}
#define TYPE(name, type) ABI(name##_SIZE, sizeof(type)); ABI(name##_ALIGN, _Alignof(type))
#define FIELD(name, type, field) ABI(name##_##field, offsetof(type, field))
#define SIZE_IS(type, expected) _Static_assert(sizeof(type) == (expected), #type " size")
#define ALIGN_IS(type, expected) _Static_assert(_Alignof(type) == (expected), #type " alignment")
#define OFFSET_IS(type, member, expected) \
    _Static_assert(offsetof(type, member) == (expected), #type "." #member " offset")
#define WIDTH_IS(type, member, expected) \
    _Static_assert(sizeof(((type *)0)->member) == (expected), #type "." #member " width")
#define VALUE_IS(name, expected) _Static_assert((name) == (expected), #name " value")
#define INIT_SECTION(name, type, init) \
    const type name##_defaults __attribute__((section(".inkboy_" #name))) = init()
#define SIGNATURE(function, type) \
    _Static_assert(__builtin_types_compatible_p(__typeof__(&(function)), type), "Native signature changed: " #function)
#define BUILTIN(function, result, arg) \
    static result (*const check_##function)(arg) __attribute__((unused)) = function
#define SIGNED_TYPE(type) _Static_assert((type)-1 < 0, #type " must be signed")
#define UNSIGNED_TYPE(type) _Static_assert((type)-1 > 0, #type " must be unsigned")
#define NAMED_OFFSET(name, type, member) ABI(name, offsetof(type, member))
#define FIELD_WIDTH(name, type, member) ABI(name, sizeof(((type *)0)->member))
#define SDK_DEFAULT(name, type, value) \
    const type name##_defaults __attribute__((section(".inkboy_" #name))) = value
#define SDK_FIELDS(name, type, ...) \
    const type name##_defaults __attribute__((section(".inkboy_" #name))) = { __VA_ARGS__ }
