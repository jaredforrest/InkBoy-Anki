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
