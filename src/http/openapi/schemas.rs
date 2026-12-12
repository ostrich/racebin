pub(super) fn refine_component_schemas(openapi: &mut utoipa::openapi::OpenApi) {
    use utoipa::openapi::schema::{AdditionalProperties, AnyOf, OneOf, Schema, SchemaType, Type};
    use utoipa::openapi::RefOr;

    if let Some(binary) = openapi
        .paths
        .paths
        .get_mut("/uploads")
        .and_then(|path| path.post.as_mut())
        .and_then(|operation| operation.request_body.as_mut())
        .and_then(|body| body.content.get_mut("application/octet-stream"))
    {
        binary.schema = None;
    }

    let Some(components) = openapi.components.as_mut() else {
        return;
    };
    if let Some(RefOr::T(Schema::Object(form))) = components.schemas.get_mut("UploadForm") {
        form.properties.insert(
            "file".into(),
            RefOr::T(Schema::Object(
                utoipa::openapi::ObjectBuilder::new()
                    .schema_type(SchemaType::AnyValue)
                    .build(),
            )),
        );
    }
    for name in [
        "CreatePasteRequest",
        "FlatCreateRequest",
        "MultipartCreateRequest",
        "UpdatePasteRequest",
    ] {
        if let Some(RefOr::T(Schema::Object(schema))) = components.schemas.get_mut(name) {
            if let Some(RefOr::T(Schema::Object(title))) = schema.properties.get_mut("title") {
                title.max_length = Some(crate::limits::MAX_TITLE_CHARACTERS);
            }
        }
    }
    if let Some(RefOr::T(Schema::OneOf(body))) = components.schemas.get_mut("BodyInput") {
        for branch in &mut body.items {
            if let RefOr::T(Schema::Object(schema)) = branch {
                schema.additional_properties =
                    Some(Box::new(AdditionalProperties::FreeForm(false)));
            }
        }
    }
    if let Some(RefOr::T(Schema::Object(schema))) = components.schemas.get_mut("Pagination") {
        if let Some(RefOr::T(Schema::Object(page_size))) = schema.properties.get_mut("page_size") {
            page_size.maximum = Some(crate::limits::MAX_PAGE_SIZE.into());
        }
    }
    for name in ["UpdatePasteRequest", "UserUpdate"] {
        if let Some(RefOr::T(Schema::Object(schema))) = components.schemas.get_mut(name) {
            schema.min_properties = Some(1);
        }
    }
    for (name, properties) in [
        (
            "CreatePasteRequest",
            &[
                "title",
                "body",
                "visibility",
                "folder_id",
                "expires_at",
                "expires_in",
                "read_limit",
            ][..],
        ),
        (
            "FlatCreateRequest",
            &[
                "title",
                "format",
                "content",
                "language",
                "visibility",
                "folder_id",
                "expires_at",
                "expires_in",
                "read_limit",
            ][..],
        ),
        (
            "MultipartCreateRequest",
            &[
                "title",
                "format",
                "content",
                "language",
                "visibility",
                "folder_id",
                "expires_at",
                "expires_in",
                "read_limit",
                "file",
            ][..],
        ),
        ("UpdatePasteRequest", &["title", "body", "visibility"][..]),
        ("UserUpdate", &["enabled", "role"][..]),
    ] {
        let Some(RefOr::T(Schema::Object(schema))) = components.schemas.get_mut(name) else {
            continue;
        };
        for property in properties {
            if let Some(value) = schema.properties.get_mut(*property) {
                remove_null(value);
            }
        }
    }
    for name in ["CreatePasteRequest", "FlatCreateRequest"] {
        let Some(RefOr::T(Schema::Object(schema))) = components.schemas.get_mut(name) else {
            continue;
        };
        schema.additional_properties = Some(Box::new(AdditionalProperties::FreeForm(false)));
        let mut neither = schema.clone();
        neither.properties.remove("expires_at");
        neither.properties.remove("expires_in");
        let mut absolute = schema.clone();
        absolute.properties.remove("expires_in");
        absolute.required.push("expires_at".into());
        let mut relative = schema.clone();
        relative.properties.remove("expires_at");
        relative.required.push("expires_in".into());
        *components.schemas.get_mut(name).unwrap() = RefOr::T(Schema::OneOf(OneOf {
            items: vec![
                RefOr::T(Schema::Object(neither)),
                RefOr::T(Schema::Object(absolute)),
                RefOr::T(Schema::Object(relative)),
            ],
            ..OneOf::default()
        }));
    }
    if let Some(RefOr::T(Schema::Object(schema))) =
        components.schemas.get_mut("MultipartCreateRequest")
    {
        schema.additional_properties = Some(Box::new(AdditionalProperties::FreeForm(false)));
        schema
            .required
            .retain(|name| name != "content" && name != "file");
        let mut expiration_variants = Vec::new();
        let mut neither = schema.clone();
        neither.properties.remove("expires_at");
        neither.properties.remove("expires_in");
        expiration_variants.push(neither);
        let mut absolute = schema.clone();
        absolute.properties.remove("expires_in");
        absolute.required.push("expires_at".into());
        expiration_variants.push(absolute);
        let mut relative = schema.clone();
        relative.properties.remove("expires_at");
        relative.required.push("expires_in".into());
        expiration_variants.push(relative);

        let mut variants = Vec::with_capacity(expiration_variants.len() * 2);
        for expiration in expiration_variants {
            let mut content = expiration.clone();
            content.required.push("content".into());
            if let Some(RefOr::T(Schema::Object(property))) = content.properties.get_mut("content")
            {
                property.min_length = Some(1);
            }
            variants.push(RefOr::T(Schema::Object(content)));
            let mut file = expiration;
            file.required.push("file".into());
            variants.push(RefOr::T(Schema::Object(file)));
        }
        *components
            .schemas
            .get_mut("MultipartCreateRequest")
            .unwrap() = RefOr::T(Schema::AnyOf(AnyOf {
            items: variants,
            ..AnyOf::default()
        }));
    }
    for name in [
        "AttachmentUploadRequest",
        "BrowserSessionResponse",
        "BearerSessionResponse",
        "AnonymousSessionResponse",
    ] {
        if let Some(RefOr::T(Schema::Object(schema))) = components.schemas.get_mut(name) {
            schema.additional_properties = Some(Box::new(AdditionalProperties::FreeForm(false)));
        }
    }
    for (name, authenticated) in [
        ("BrowserSessionResponse", true),
        ("BearerSessionResponse", true),
        ("AnonymousSessionResponse", false),
    ] {
        let Some(RefOr::T(Schema::Object(schema))) = components.schemas.get_mut(name) else {
            continue;
        };
        let Some(RefOr::T(Schema::Object(authenticated_schema))) =
            schema.properties.get_mut("authenticated")
        else {
            continue;
        };
        authenticated_schema.enum_values = Some(vec![serde_json::json!(authenticated)]);
    }

    fn remove_null(value: &mut RefOr<Schema>) {
        let RefOr::T(schema) = value else {
            return;
        };
        match schema {
            Schema::Object(object) => {
                if let SchemaType::Array(types) = &mut object.schema_type {
                    types.retain(|value| *value != Type::Null);
                    if types.len() == 1 {
                        object.schema_type = SchemaType::Type(types[0].clone());
                    }
                }
            }
            Schema::OneOf(one_of) => {
                one_of.items.retain(|item| {
                    !matches!(item, RefOr::T(Schema::Object(object)) if object.schema_type == SchemaType::Type(Type::Null))
                });
                if one_of.items.len() == 1 {
                    *value = one_of.items[0].clone();
                }
            }
            _ => {}
        }
    }
}
