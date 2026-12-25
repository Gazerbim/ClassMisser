use log::error;
use polars::{
    df,
    error::{ErrString, PolarsResult},
    io::{
        SerReader, SerWriter,
        csv::{read::CsvReader, write::CsvWriter},
    },
    lazy::{
        dsl::{col, lit, when},
        frame::IntoLazy,
    },
    prelude::CsvReadOptions,
    series::Series,
};
use std::fs;

pub struct AccountManager {}

impl AccountManager {
    pub fn new() -> AccountManager {
        AccountManager {}
    }

    pub fn login(&self, username: String, password: String) -> PolarsResult<()> {
        let polar = CsvReadOptions::default()
            .with_has_header(true)
            .try_into_reader_with_file_path(Some("src/data/accounts.csv".into()))?
            .finish()?;

        let users = polar.column("username")?;
        let index = match self.get_user_index(users, &username) {
            Ok(_i) => _i,
            Err(_e) => {
                error!("User {} index not found. Polars: {}", username, _e);
                -1
            }
        };
        if index >= 0 {
            let pass = polar.column("password")?.get(index as usize)?.to_string();
            let pass = pass.clone()[1..pass.len() - 1].to_string();
            if password == pass {
                return Ok(());
            }
        }
        Err(polars::error::PolarsError::NoData(ErrString::from(
            "No user found",
        )))
    }

    pub fn create_account(&self, username: String, password: String) -> PolarsResult<()> {
        let polar = CsvReadOptions::default()
            .with_has_header(true)
            .try_into_reader_with_file_path(Some("src/data/accounts.csv".into()))?
            .finish()?;
        let users = polar.column("username")?;
        let exists = match self.get_user_index(users, &username) {
            Ok(_i) => _i,
            Err(_e) => {
                error!("User {} index not found. Polars: {}", username, _e);
                -1
            }
        };
        if exists == -1 {
            self.append_row(username, password)?;
            return Ok(());
        }
        Err(polars::error::PolarsError::Duplicate(ErrString::from(
            "This user already exists",
        )))
    }

    fn append_row(&self, username: String, password: String) -> PolarsResult<()> {
        let file_path = "src/data/accounts.csv".to_string();
        // Read existing file, or start with an empty frame
        let file = fs::File::open(&file_path)?;
        let df = if fs::metadata(&file_path).is_ok() {
            CsvReader::new(file).finish()?
        } else {
            df![
                "username" => [""],
                "password" => [""],
                "points" => [0i64],
            ]?
            .clear() // drop the placeholder row
        };

        // Build the new row
        let new_row = df![
            "username" => [username],
            "password" => [password],
            "points" => [0i64],
        ]?;
        let mut df = df.vstack(&new_row)?;

        // Append and write back
        let mut f = fs::File::create(&file_path)?;
        CsvWriter::new(&mut f)
            .include_header(true)
            .finish(&mut df)?;

        Ok(())
    }

    fn get_user_index(&self, users: &Series, username: &String) -> PolarsResult<i32> {
        for i in 0..users.len() {
            let specific_user = users.get(i)?.to_string();
            let specific_user = specific_user.clone()[1..specific_user.len() - 1].to_string();
            if *username == specific_user {
                return Ok(i as i32);
            }
        }
        return Err(polars::error::PolarsError::NoData(ErrString::from(
            "User not found",
        )));
    }

    pub fn get_user_points(&self, username: &String) -> PolarsResult<usize> {
        let polar = CsvReadOptions::default()
            .with_has_header(true)
            .try_into_reader_with_file_path(Some("src/data/accounts.csv".into()))?
            .finish()?;
        let users = polar.column("username")?;
        let index = match self.get_user_index(users, &username) {
            Ok(_i) => _i,
            Err(_e) => {
                error!("User {} index not found. Polars: {}", username, _e);
                -1
            }
        };
        if index >= 0 {
            let points = polar.column("points")?.get(index as usize)?;
            if points.is_integer() {
                let points = points.try_extract::<i32>()?;
                if points >= 0 {
                    return Ok(points as usize);
                }
            }
        }
        Err(polars::error::PolarsError::NoData(ErrString::from(
            "Player not found",
        )))
    }

    pub fn set_user_points(&self, username: &String, points: i32) -> PolarsResult<()> {
        let file_path = "src/data/accounts.csv".to_string();
        // Read existing file, or start with an empty frame
        let file = fs::File::open(&file_path)?;
        let df = if fs::metadata(&file_path).is_ok() {
            CsvReader::new(file).finish()?
        } else {
            df![
                "username" => [""],
                "password" => [""],
                "points" => [0i64],
            ]?
            .clear() // drop the placeholder row
        };

        let mut df = df
            .lazy()
            .with_column(
                when(col("username").eq(lit(username.as_str())))
                    .then(lit(points))
                    .otherwise(col("points"))
                    .alias("points"),
            )
            .collect()?;

        let mut f = fs::File::create(&file_path)?;
        CsvWriter::new(&mut f)
            .include_header(true)
            .finish(&mut df)?;

        Ok(())
    }
}
