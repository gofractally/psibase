/* The one reading of stored code, for C and C++ (doc/consensus/claims.md, section 5).
 *
 * Code is stored as one complete Brotli stream (RFC 7932) whose uploader states what it
 * inflates to. These functions are the Rust crate psibase_code, which the Rust node runs:
 * the native node program written in C++ links them (libpsibase_code_c.a) so that both
 * nodes give one answer for every stream. No function here keeps state, and each may be
 * called from any thread.
 *
 * FOR NATIVE PROGRAMS ONLY. No wasm links this library: a service, a plugin or a test
 * that runs as a wasm is of one language. C++ that runs as a wasm and has to form code
 * puts the module in a stream without compressing it, in its own few lines (the vector
 * file's `notCompressed`). No service decides what code is: the node does, with these
 * functions.
 */
#ifndef PSIBASE_CODE_H
#define PSIBASE_CODE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* What a function answers: 0, or why the bytes are not code. */
enum {
   PSIBASE_CODE_OK = 0,
   PSIBASE_CODE_NOT_A_STREAM = 1,       /* damaged, ends early, or needs the large window */
   PSIBASE_CODE_BYTES_AFTER_THE_END = 2, /* bytes follow the end of the stream */
   PSIBASE_CODE_TOO_LARGE = 3,          /* inflates to more than the limit it was read with */
   PSIBASE_CODE_OTHER_SIZE = 4,         /* inflates to another size than was stated */
   PSIBASE_CODE_ABOVE_THE_LIMIT = 5,    /* the stated size is above the limit for a module */
   PSIBASE_CODE_FAULT = -1              /* a fault of this library: never expected */
};

/* The most a module may inflate to, on any chain. */
uint32_t psibase_code_max_inflated(void);

/* THE RULE A NODE HOLDS STORED CODE TO. `code` (code_len bytes) is held to `inflated_size`:
 * the size is within the limit (checked before anything is inflated), and the bytes are one
 * stream that inflates to exactly that size.
 *
 * On PSIBASE_CODE_OK, *module is the module: exactly inflated_size bytes, to be given back
 * with psibase_code_free(*module, inflated_size). On any other answer *module is NULL. */
int32_t psibase_code_stored_module(const uint8_t* code,
                                   size_t         code_len,
                                   uint32_t       inflated_size,
                                   uint8_t**      module);

/* The size `code` inflates to, where it is one stream of at most `limit` bytes: for code
 * that comes with no stated size (a block header's). Nothing is kept. On any answer but
 * PSIBASE_CODE_OK *size is 0. */
int32_t psibase_code_inflated_size(const uint8_t* code,
                                   size_t         code_len,
                                   uint64_t       limit,
                                   uint64_t*      size);

/* The text a node refuses code with, for an answer of 1 to 5: the same text in both nodes.
 * A string that ends in a zero byte and is never freed. NULL for any other number. */
const char* psibase_code_text(int32_t why);

/* A module as code: one stream that psibase_code_stored_module takes back with
 * inflated_size = module_len. `quick` 0: the encoder's highest quality, for code that is
 * published. Any other value: made quickly, for a row that is made where it is used (a
 * test's service, a node's own). As a rule the two give different bytes for the same
 * module. That is no promise: bytes that neither can compress can come out the same from
 * both (seen at eight sizes from 1 to 262,144 bytes, and not at 262,145; a test of
 * rust/psibase_code holds both). Either way the stream states a window fitted to the module
 * (doc/consensus/claims.md, section 5, "The window").
 *
 * On PSIBASE_CODE_OK, *code and *code_len are the stream, to be given back with
 * psibase_code_free(*code, *code_len). */
int32_t psibase_code_compress(const uint8_t* module,
                              size_t         module_len,
                              int32_t        quick,
                              uint8_t**      code,
                              size_t*        code_len);

/* Gives back bytes a function here handed out, with the length it handed them out with.
 * NULL is accepted and does nothing. */
void psibase_code_free(uint8_t* bytes, size_t len);

#ifdef __cplusplus
}
#endif

#endif
