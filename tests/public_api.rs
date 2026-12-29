use dad_lang::{DadError, DadResult, HostContext, HostFunctionDoc, Value, Vm};

fn host_double(args: Vec<Value>, _ctx: &mut HostContext) -> DadResult<Value> {
    match args.first() {
        Some(Value::Number(n)) => Ok(Value::Number(*n * 2.0)),
        _ => Err(DadError::runtime("المتوقع رقم واحد")),
    }
}

#[test]
fn external_rust_host_api_is_public_and_callable() {
    let mut vm = Vm::new();
    vm.define_host_documented(HostFunctionDoc {
        name: "مضاعف".into(),
        signature: "مضاعف(رقم)".into(),
        description: "يضاعف الرقم".into(),
        example: "اطبع(مضاعف(4))".into(),
    }, host_double);
    assert!(vm.host.documentation.contains_key("مضاعف"));
}
