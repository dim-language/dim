use super::symbols::{Fields, File, Shape, Signature, Ty};
use syn::{Attribute, FnArg, GenericArgument, ImplItem, Item, PathArguments, TraitItem, Type, ext::IdentExt};

fn conditional(attrs: &[Attribute]) -> bool {
    attrs
        .iter()
        .any(|a| a.path().is_ident("cfg") || a.path().is_ident("cfg_attr"))
}

fn ty(t: &Type, owner: Option<&str>) -> Ty {
    let path = match t {
        Type::Slice(slice) => return Ty::List(Box::new(ty(&slice.elem, owner))),
        Type::Reference(r) => return ty(&r.elem, owner),
        Type::Paren(p) => return ty(&p.elem, owner),
        Type::Tuple(tuple) if tuple.elems.is_empty() => return Ty::Void,
        Type::Path(p) if p.qself.is_none() && p.path.segments.len() == 1 => &p.path,
        _ => return Ty::Unknown,
    };
    let segment = &path.segments[0];
    let name = segment.ident.unraw().to_string();
    if matches!(name.as_str(), "HashMap" | "BTreeMap")
        && let PathArguments::AngleBracketed(args) = &segment.arguments
        && args.args.len() == 2
        && let (GenericArgument::Type(k), GenericArgument::Type(v)) = (&args.args[0], &args.args[1])
    {
        return Ty::Map(Box::new(ty(k, owner)), Box::new(ty(v, owner)));
    }
    if let PathArguments::AngleBracketed(args) = &segment.arguments
        && args.args.len() == 1
        && let GenericArgument::Type(inner) = &args.args[0]
    {
        return match name.as_str() {
            "Vec" => Ty::List(Box::new(ty(inner, owner))),
            "Option" => Ty::Optional(Box::new(ty(inner, owner))),
            _ => Ty::Unknown,
        };
    }
    if !segment.arguments.is_none() {
        return Ty::Unknown;
    }
    match name.as_str() {
        "String" | "str" => Ty::Primitive("string"),
        "bool" => Ty::Primitive("bool"),
        "f32" | "f64" => Ty::Primitive("float"),
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128" | "usize" => {
            Ty::Primitive("int")
        }
        "Self" => owner.map_or(Ty::Unknown, |s| Ty::Named(s.into())),
        _ => Ty::Named(name),
    }
}

fn function(file: &mut File, owner: Option<&str>, sig: &syn::Signature, unsupported: bool) {
    let id = sig.ident.unraw();
    let key = owner.map_or_else(|| id.to_string(), |o| format!("{o}.{id}"));
    let mut params = Vec::new();
    let mut unknown = unsupported || sig.variadic.is_some() || sig.generics.type_params().next().is_some();
    for arg in &sig.inputs {
        match arg {
            FnArg::Receiver(r) => unknown |= conditional(&r.attrs),
            FnArg::Typed(p) => {
                unknown |= conditional(&p.attrs);
                params.push(ty(&p.ty, owner));
            }
        }
    }
    let returns = match &sig.output {
        syn::ReturnType::Default => Ty::Void,
        syn::ReturnType::Type(_, t) => ty(t, owner),
    };
    let shape = if unknown {
        Shape::Unknown
    } else {
        Shape::Call(Signature {
            params,
            returns,
            is_async: sig.asyncness.is_some(),
            is_static: owner.is_some() && sig.receiver().is_none(),
        })
    };
    file.add(key, id.span().start().line, shape);
}

pub(super) fn parse(text: &str) -> Result<File, &'static str> {
    let ast = syn::parse_file(text).map_err(|_| "could not parse Rust source")?;
    if conditional(&ast.attrs) {
        return Err("conditional Rust source");
    }
    let mut file = File::default();
    for item in &ast.items {
        match item {
            Item::Fn(f) => function(&mut file, None, &f.sig, conditional(&f.attrs)),
            Item::Struct(s) => {
                let name = s.ident.unraw().to_string();
                let shape = if conditional(&s.attrs) || s.generics.type_params().next().is_some() {
                    Shape::Unknown
                } else {
                    let mut fields = Fields::default();
                    for field in &s.fields {
                        let Some(id) = &field.ident else {
                            fields.incomplete = true;
                            continue;
                        };
                        let t = if conditional(&field.attrs) {
                            Ty::Unknown
                        } else {
                            ty(&field.ty, Some(&name))
                        };
                        fields.insert(id.unraw().to_string(), t);
                    }
                    Shape::Struct(fields)
                };
                file.add(name, s.ident.span().start().line, shape);
            }
            Item::Trait(t) => {
                let owner = t.ident.unraw().to_string();
                let unsupported = conditional(&t.attrs) || t.generics.type_params().next().is_some();
                file.add(
                    owner.clone(),
                    t.ident.span().start().line,
                    if unsupported { Shape::Unknown } else { Shape::Trait },
                );
                if !t.supertraits.is_empty() {
                    file.incomplete_owners.insert(owner.clone());
                }
                for item in &t.items {
                    match item {
                        TraitItem::Fn(m) => {
                            function(&mut file, Some(&owner), &m.sig, unsupported || conditional(&m.attrs))
                        }
                        TraitItem::Macro(_) => {
                            file.incomplete_owners.insert(owner.clone());
                        }
                        _ => {}
                    }
                }
            }
            Item::Impl(i) => {
                let Type::Path(p) = &*i.self_ty else { continue };
                let Some(segment) = p.path.segments.last() else {
                    continue;
                };
                let owner = segment.ident.unraw().to_string();
                let unsupported =
                    conditional(&i.attrs) || p.path.get_ident().is_none() || i.generics.type_params().next().is_some();
                if let Some((path, _)) = &i.trait_
                    && let Some(id) = path.get_ident()
                    && !unsupported
                    && i.modifiers.polarity.is_none()
                {
                    file.implementations
                        .entry(owner.clone())
                        .or_default()
                        .insert(id.unraw().to_string());
                }
                for item in &i.items {
                    match item {
                        ImplItem::Fn(m) => {
                            function(&mut file, Some(&owner), &m.sig, unsupported || conditional(&m.attrs))
                        }
                        ImplItem::Macro(_) => {
                            file.incomplete_owners.insert(owner.clone());
                        }
                        _ => {}
                    }
                }
            }
            // A re-export or nested module can hide declarations outside this index.
            Item::Use(u) if !matches!(u.vis, syn::Visibility::Inherited) => file.incomplete = true,
            Item::Macro(_) | Item::Mod(_) => file.incomplete = true,
            _ => {}
        }
    }
    Ok(file)
}
