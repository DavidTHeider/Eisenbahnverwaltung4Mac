// The whole surface between Swift and Rust: three functions, JSON in and out.
//
// Deliberately small. Every command goes through `ebv_call`; adding one never
// changes this header, and there is exactly one place where memory changes
// hands.
#ifndef EISENBAHN_H
#define EISENBAHN_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Bytes owned by Rust. Hand every one back to `ebv_free` exactly once.
typedef struct EbvReply {
    uint8_t *_Nullable data;
    size_t length;
    /// 0 = success, `data` is the JSON result.
    /// 1 = failure, `data` is a JSON user error (code, message, remedy, …).
    /// 2 = success, and the open collection was replaced: reload everything.
    int32_t status;
} EbvReply;

/// Sets up logging, takes the instance lock and opens the collection.
/// Call once, before any `ebv_call`. A collection that cannot be opened is
/// not a failure here; the first command reports it with a proper message.
EbvReply ebv_start(void);

/// Runs one command. Safe to call from any thread.
EbvReply ebv_call(const uint8_t *_Nullable command, size_t command_length,
                  const uint8_t *_Nullable arguments, size_t arguments_length);

void ebv_free(EbvReply reply);

#ifdef __cplusplus
}
#endif

#endif
