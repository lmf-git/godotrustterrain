RUST_DIR  := rust
BIN_DIR   := godot/bin

# ── macOS library names ───────────────────────────────────────────────────────
LIB_SRC_DEBUG   := $(RUST_DIR)/target/debug/libgodot_terrain.dylib
LIB_SRC_RELEASE := $(RUST_DIR)/target/release/libgodot_terrain.dylib
LIB_DST_DEBUG   := $(BIN_DIR)/libgodot_terrain.debug.dylib
LIB_DST_RELEASE := $(BIN_DIR)/libgodot_terrain.release.dylib

# ── Linux library names ───────────────────────────────────────────────────────
SO_SRC_DEBUG    := $(RUST_DIR)/target/debug/libgodot_terrain.so
SO_SRC_RELEASE  := $(RUST_DIR)/target/release/libgodot_terrain.so
SO_DST_DEBUG    := $(BIN_DIR)/libgodot_terrain.debug.so
SO_DST_RELEASE  := $(BIN_DIR)/libgodot_terrain.release.so

.PHONY: all debug release clean

# Default: debug build (fast iteration)
all: debug

debug:
	cd $(RUST_DIR) && cargo build
	@mkdir -p $(BIN_DIR)
ifeq ($(shell uname),Darwin)
	cp $(LIB_SRC_DEBUG) $(LIB_DST_DEBUG)
	# Ad-hoc sign so macOS 15 (Sequoia) loads the library without crashing.
	codesign --force --sign - $(LIB_DST_DEBUG)
	@echo "✓ debug library signed and copied to $(LIB_DST_DEBUG)"
else
	cp $(SO_SRC_DEBUG) $(SO_DST_DEBUG)
	@echo "✓ debug library copied to $(SO_DST_DEBUG)"
endif

release:
	cd $(RUST_DIR) && cargo build --release
	@mkdir -p $(BIN_DIR)
ifeq ($(shell uname),Darwin)
	cp $(LIB_SRC_RELEASE) $(LIB_DST_RELEASE)
	codesign --force --sign - $(LIB_DST_RELEASE)
	@echo "✓ release library signed and copied to $(LIB_DST_RELEASE)"
else
	cp $(SO_SRC_RELEASE) $(SO_DST_RELEASE)
	@echo "✓ release library copied to $(SO_DST_RELEASE)"
endif

clean:
	cd $(RUST_DIR) && cargo clean
	rm -f $(BIN_DIR)/libgodot_terrain.*.dylib \
	      $(BIN_DIR)/libgodot_terrain.*.so \
	      $(BIN_DIR)/godot_terrain.*.dll
