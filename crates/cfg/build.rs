//! # build
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-06-05
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

// Module tree mirroring src/ so `crate::` references inside include!()-d
// source files resolve correctly against the build-script crate root.
// We use include!(concat!(env!("CARGO_MANIFEST_DIR"), ...)) to produce
// absolute paths, avoiding #[path = "../"] traversal through non-existent dirs.

// Mirrors the constant of the same name in src/lib.rs - `project_settings.rs`
// is include!()-d into this separate build-script crate root, so it needs its
// own copy of anything from `crate::` that it references.
#[allow(dead_code)]
pub const CURRENT_PROJECT_SCHEMA_VERSION: u32 = 7;

// The file extensions the generated `pipeline_command.rs` names
// (`#[cmdsmeta(file_extensions = SOME_CONSTANT)]`).
#[allow(dead_code)]
mod file_extensions {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/file_extensions.rs"
    ));
}
#[allow(unused_imports)]
use file_extensions::*;

mod utils {
    pub mod hex_colors {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/utils/hex_colors.rs"
        ));
    }
}
mod types {
    pub mod classes {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/types/classes.rs"));
    }
    // The schema only needs some of the ids; the rest are unused here.
    #[allow(dead_code)]
    pub mod ids {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/types/ids.rs"));
    }
    pub mod units {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/types/units.rs"));
    }
    // The schema only needs `ImageDimensionality`; the rest are unused here.
    #[allow(dead_code)]
    pub mod image {
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/types/image.rs"));
    }
}
mod core_types {
    pub use super::types::classes::{ObjectClass, SegmentationClass};
    pub use super::types::ids::ImageAddress;
    pub use super::types::ids::ImageChannelIdx;
    pub use super::types::ids::MemoryId;
    pub use super::types::units::{PixelUnits, SizeUnits, SizeUnitsRel};
}
mod settings {
    pub mod meta_data {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/meta_data.rs"
        ));
    }
    pub mod templates {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/templates.rs"
        ));
    }
    pub mod classification_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/classification_settings.rs"
        ));
    }
    #[allow(dead_code)]
    pub mod object_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/object_settings.rs"
        ));
    }
    // Only the types are needed for the schema, not their helpers.
    #[allow(dead_code)]
    pub mod export_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/export_settings.rs"
        ));
    }
    // Markers, leave-out reasons, z-projection: helpers the app uses,
    // not the schema.
    #[allow(dead_code)]
    pub mod images_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/images_settings.rs"
        ));
    }
    pub mod parameter_def {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/parameter_def.rs"
        ));
    }
    pub mod pipeline_command_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/pipeline_command_settings.rs"
        ));
    }
    #[allow(unused_parens)]
    pub mod pipeline_command {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/pipeline_command.rs"
        ));
    }
    // Only the types are needed for the schema, not their helpers.
    #[allow(dead_code)]
    pub mod pipeline_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/pipeline_settings.rs"
        ));
    }
    #[allow(dead_code)]
    pub mod modules {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/modules.rs"
        ));
    }
    // Only the types are needed for the schema, not their helpers.
    #[allow(dead_code)]
    pub mod grouping_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/grouping_settings.rs"
        ));
    }
    #[allow(dead_code)]
    pub mod plate_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/plate_settings.rs"
        ));
    }
    pub mod project_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/project_settings.rs"
        ));
    }
    // `command_key` is only used by the interpreter.
    #[allow(dead_code)]
    pub mod script_names {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/script_names.rs"
        ));
    }
    // Only the types are needed for the schema, not their helpers.
    #[allow(dead_code)]
    pub mod ai_learning_object_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/ai_learning_object_settings.rs"
        ));
    }
    pub mod ai_learning_pixel_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/ai_learning_pixel_settings.rs"
        ));
    }
    pub mod ai_learning_settings {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/settings/ai_learning_settings.rs"
        ));
    }
}

#[path = "build/pipeline_commands_generator.rs"]
mod pipeline_commands_generator_old;

#[path = "build/json_schema_builder.rs"]
mod schema_generator;

#[path = "build/script_reference_builder.rs"]
mod script_reference_builder;

fn main() {
    // Build script sources
    println!("cargo:rerun-if-changed=build/pipeline_commands_generator.rs");
    println!("cargo:rerun-if-changed=build/json_schema_builder.rs");
    println!("cargo:rerun-if-changed=build/script_reference_builder.rs");
    println!("cargo:rerun-if-changed=build/script_reference_intro.md");
    // Input: type definitions included by the build script
    println!("cargo:rerun-if-changed=src/utils/hex_colors.rs");
    println!("cargo:rerun-if-changed=src/types/classes.rs");
    println!("cargo:rerun-if-changed=src/types/ids.rs");
    println!("cargo:rerun-if-changed=src/types/units.rs");
    println!("cargo:rerun-if-changed=src/settings/classification_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/object_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/images_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/export_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/parameter_def.rs");
    println!("cargo:rerun-if-changed=src/settings/pipeline_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/modules.rs");
    println!("cargo:rerun-if-changed=src/settings/grouping_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/plate_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/project_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/script_names.rs");
    println!("cargo:rerun-if-changed=src/settings/meta_data.rs");
    println!("cargo:rerun-if-changed=src/settings/templates.rs");
    println!("cargo:rerun-if-changed=src/settings/ai_learning_object_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/ai_learning_pixel_settings.rs");
    println!("cargo:rerun-if-changed=src/settings/ai_learning_settings.rs");
    // Input: algo structs the generator reads to produce pipeline_command*.rs
    println!("cargo:rerun-if-changed=../core/src/algos");
    println!("cargo:rerun-if-changed=../core/src/dataset");

    if let Err(e) = pipeline_commands_generator_old::generate_mappings() {
        eprintln!("Command Mapping Error: {}", e);
        std::process::exit(1);
    }

    if let Err(e) = schema_generator::generate_project_struct_schema() {
        eprintln!("Schema generator Error: {}", e);
        std::process::exit(1);
    }

    if let Err(e) = schema_generator::generate_template_schemas() {
        eprintln!("Template schema generator Error: {}", e);
        std::process::exit(1);
    }

    if let Err(e) = schema_generator::generate_ai_learning_settings_schema() {
        eprintln!("AI learning settings schema generator Error: {}", e);
        std::process::exit(1);
    }

    if let Err(e) = script_reference_builder::generate_script_reference() {
        eprintln!("Script reference generator Error: {}", e);
        std::process::exit(1);
    }
}
