pub(super) fn normalize_problem_media_types(openapi: &mut utoipa::openapi::OpenApi) {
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
            for response in operation.responses.responses.values_mut() {
                let RefOr::T(response) = response else {
                    continue;
                };
                let is_problem = response
                    .content
                    .get("application/json")
                    .and_then(|content| content.schema.as_ref())
                    .is_some_and(|schema| {
                        matches!(schema, RefOr::Ref(reference) if reference.ref_location == "#/components/schemas/ProblemDetails")
                    });
                if is_problem {
                    let content = response.content.shift_remove("application/json").unwrap();
                    response
                        .content
                        .insert("application/problem+json".into(), content);
                }
            }
        }
    }
}
