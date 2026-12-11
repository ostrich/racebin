pub(super) fn refine_parameter_schemas(openapi: &mut utoipa::openapi::OpenApi) {
    use utoipa::openapi::schema::Schema;
    use utoipa::openapi::RefOr;

    let enum_schemas = openapi
        .components
        .as_ref()
        .map(|components| {
            ["PasteSort", "SortDirection"]
                .into_iter()
                .filter_map(|name| {
                    components
                        .schemas
                        .get(name)
                        .and_then(|schema| match schema {
                            RefOr::T(schema) => Some((name, schema.clone())),
                            RefOr::Ref(_) => None,
                        })
                })
                .collect::<std::collections::HashMap<_, _>>()
        })
        .unwrap_or_default();
    for item in openapi.paths.paths.values_mut() {
        for operation in [
            &mut item.get,
            &mut item.post,
            &mut item.patch,
            &mut item.delete,
            &mut item.put,
        ]
        .into_iter()
        .flatten()
        {
            for parameter in operation.parameters.iter_mut().flatten() {
                match parameter.name.as_str() {
                    "page_size" => {
                        if let Some(RefOr::T(Schema::Object(schema))) = parameter.schema.as_mut() {
                            schema.maximum = Some(crate::limits::MAX_PAGE_SIZE.into());
                            schema.default = Some(crate::limits::DEFAULT_PAGE_SIZE.into());
                        }
                    }
                    "title" => {
                        if let Some(RefOr::T(Schema::Object(schema))) = parameter.schema.as_mut() {
                            schema.max_length = Some(crate::limits::MAX_TITLE_CHARACTERS);
                        }
                    }
                    "sort" | "direction" => {
                        let (component, default) = if parameter.name == "sort" {
                            ("PasteSort", "created")
                        } else {
                            ("SortDirection", "desc")
                        };
                        if let Some(schema) = enum_schemas.get(component) {
                            let mut schema = schema.clone();
                            if let Schema::Object(object) = &mut schema {
                                object.default = Some(default.into());
                            }
                            parameter.schema = Some(RefOr::T(schema));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if let Some(components) = openapi.components.as_mut() {
        components.schemas.remove("PasteSort");
        components.schemas.remove("SortDirection");
    }
}

pub(super) fn constrain_numeric_path_ids(openapi: &mut utoipa::openapi::OpenApi) {
    use utoipa::openapi::path::ParameterIn;
    use utoipa::openapi::schema::Schema;
    use utoipa::openapi::RefOr;

    for item in openapi.paths.paths.values_mut() {
        for operation in [
            &mut item.get,
            &mut item.post,
            &mut item.patch,
            &mut item.delete,
            &mut item.put,
        ]
        .into_iter()
        .flatten()
        {
            for parameter in operation.parameters.iter_mut().flatten() {
                if parameter.parameter_in != ParameterIn::Path
                    || !matches!(
                        parameter.name.as_str(),
                        "id" | "attachment_id" | "folder_id"
                    )
                {
                    continue;
                }
                if let Some(RefOr::T(Schema::Object(schema))) = parameter.schema.as_mut() {
                    schema.minimum = Some(1.into());
                }
            }
        }
    }
}

pub(super) fn normalize_optional_header_schemas(openapi: &mut utoipa::openapi::OpenApi) {
    use utoipa::openapi::path::ParameterIn;
    use utoipa::openapi::schema::{Schema, SchemaType, Type};
    use utoipa::openapi::{RefOr, Required};

    for item in openapi.paths.paths.values_mut() {
        for operation in [
            &mut item.get,
            &mut item.post,
            &mut item.patch,
            &mut item.delete,
            &mut item.put,
        ]
        .into_iter()
        .flatten()
        {
            for parameter in operation.parameters.iter_mut().flatten() {
                if parameter.parameter_in != ParameterIn::Header
                    || parameter.required != Required::False
                {
                    continue;
                }
                let Some(RefOr::T(Schema::Object(schema))) = parameter.schema.as_mut() else {
                    continue;
                };
                let SchemaType::Array(types) = &mut schema.schema_type else {
                    continue;
                };
                types.retain(|value| *value != Type::Null);
                if types.len() == 1 {
                    schema.schema_type = SchemaType::Type(types[0].clone());
                }
            }
        }
    }
}
