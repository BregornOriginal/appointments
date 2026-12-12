use bookflow_backend::{
    global_authority_application::GlobalAuthorityApplicationService, identity::UserId,
};
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), String> {
    let (command, user_id, operator_id) = parse(&std::env::args().skip(1).collect::<Vec<_>>())?;
    let database_url =
        std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set".to_owned())?;
    let pool = PgPoolOptions::new()
        .max_connections(3)
        .connect(&database_url)
        .await
        .map_err(|_| "database connection failed".to_owned())?;
    let service = GlobalAuthorityApplicationService::new(pool);
    match command.as_str() {
        "grant" => {
            let result = service
                .grant(user_id.unwrap(), &operator_id.unwrap())
                .await
                .map_err(|error| error.to_string())?;
            println!(
                "{}",
                if result.is_some() {
                    "grant applied"
                } else {
                    "grant no-op"
                }
            );
        }
        "revoke" => {
            let result = service
                .revoke(user_id.unwrap(), &operator_id.unwrap())
                .await
                .map_err(|error| error.to_string())?;
            println!(
                "{}",
                if result.is_some() {
                    "revoke applied"
                } else {
                    "revoke no-op"
                }
            );
        }
        "list" => {
            for authority in service.list().await.map_err(|error| error.to_string())? {
                println!("{} {:?}", authority.user_id().as_uuid(), authority.status());
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn parse(args: &[String]) -> Result<(String, Option<UserId>, Option<String>), String> {
    let Some(command) = args.first() else {
        return Err("usage: bookflow-admin <grant|revoke|list>".into());
    };
    if command == "list" {
        return if args.len() == 1 {
            Ok((command.clone(), None, None))
        } else {
            Err("list accepts no arguments".into())
        };
    }
    if command != "grant" && command != "revoke" {
        return Err("unknown command".into());
    }
    let mut user = None;
    let mut operator = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--user-id" => {
                if user.is_some() {
                    return Err("duplicate --user-id".into());
                }
                index += 1;
                let value = args.get(index).ok_or("missing --user-id value")?;
                user = Some(
                    Uuid::parse_str(value)
                        .map(UserId::new)
                        .map_err(|_| "invalid UUID".to_owned())?,
                );
            }
            "--operator-id" => {
                if operator.is_some() {
                    return Err("duplicate --operator-id".into());
                }
                index += 1;
                operator = Some(
                    args.get(index)
                        .ok_or("missing --operator-id value")?
                        .clone(),
                );
            }
            _ => return Err("unknown argument".into()),
        }
        index += 1;
    }
    if user.is_none()
        || operator
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
    {
        return Err("grant and revoke require --user-id and --operator-id".into());
    }
    Ok((command.clone(), user, operator))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn parse_rejects_unknown_arguments_and_malformed_uuid() {
        assert!(parse(&["grant".into(), "--unknown".into()]).is_err());
        assert!(
            parse(&[
                "grant".into(),
                "--user-id".into(),
                "bad".into(),
                "--operator-id".into(),
                "ops".into()
            ])
            .is_err()
        );
    }

    #[test]
    fn parse_accepts_list_and_requires_mutation_arguments() {
        assert!(parse(&["list".into()]).is_ok());
        assert!(parse(&["grant".into()]).is_err());
    }

    #[test]
    fn parse_rejects_duplicate_empty_and_unexpected_arguments() {
        let args = |operator: &str| {
            vec![
                "grant".into(),
                "--user-id".into(),
                "00000000-0000-0000-0000-000000000001".into(),
                "--operator-id".into(),
                operator.into(),
            ]
        };
        assert!(
            parse(
                &[
                    args("ops"),
                    vec![
                        "--user-id".into(),
                        "00000000-0000-0000-0000-000000000001".into()
                    ]
                ]
                .concat()
            )
            .is_err()
        );
        assert!(
            parse(&[args("ops"), vec!["--operator-id".into(), "other".into()]].concat()).is_err()
        );
        assert!(parse(&args("")).is_err());
        assert!(parse(&args(" \t")).is_err());
        assert!(parse(&["list".into(), "--user-id".into()]).is_err());
        assert!(parse(&["grant".into(), "--user-id".into()]).is_err());
    }
}
