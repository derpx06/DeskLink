// The engine's C interface (engine/src/api.rs, docs/ENGINE-API.md). Everything but these is JSON.
#ifndef CDESKLINK_H
#define CDESKLINK_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// UTF-8 JSON, valid only during the call; on the engine's own thread.
typedef void (*desklink_say)(const uint8_t *text, size_t length);

uint32_t desklink_version(void);
bool desklink_start(desklink_say say);
char *desklink_call(const uint8_t *text, size_t length);
void desklink_free(char *text);
void desklink_stop(void);

#endif
