
### DEX admission details

The private reader accepts one 035 image, at most 1 MiB. Maximum 512
strings of 256 UTF-16 units and 384 UTF-8 bytes each, 192 types, 128
prototypes, 64 instance fields, 192 methods, 16 concrete classes,
12 parameters, 32 registers and 1024 code units per method, 8192 total.
No executable debug information, annotations, catch handlers, static field
storage or class initializers. Methods use distinct ordered index deltas.
The profile consumes type lists and class data in canonical order.
Reference-only external framework types are resolved against a fixed
signature table. Never resolve a package-supplied framework class or an
unknown overload by name alone. Every code-bearing method needs a verified
instruction stream before the first allocation. Require that a constructor
initializes its receiver, reject use of a fresh object before construction,
and validate exact receiver and argument compatibility. A method or
result that requires an unimplemented word width is unavailable.
Bound live objects, call frames, dispatches and cumulative execution.
