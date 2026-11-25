use std::path::PathBuf;

use rustigram::prelude::*;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    let bot = Bot::new(std::env::var("BOT_TOKEN")?)?;

    bot.dispatcher()
        .on(filters::command("start"), handler_fn(start))
        .on(filters::message(), handler_fn(echo))
        .build()
        .polling()
        .await?;

    Ok(())
}

async fn start(ctx: Context) -> BotResult<()> {
    let allowed_id: i64 = std::env::var("ALLOWED_USER_ID")
        .expect("ALLOWED_USER_ID must be in .env")
        .trim()
        .parse()
        .expect("ALLOWED_USER_ID must be a number");

    if ctx.from_id() != Some(allowed_id) {
        return Ok(());
    }
    if let Some(r) = ctx.reply("Hello Joshua!") {
        r.await?;
    }
    Ok(())
}

async fn echo(ctx: Context) -> BotResult<()> {
    let allowed_id: i64 = std::env::var("ALLOWED_USER_ID")
        .expect("ALLOWED_USER_ID must be in .env")
        .trim()
        .parse()
        .expect("ALLOWED_USER_ID must be a number");

    println!("{:?}", ctx.from_id());
    if ctx.from_id() != Some(allowed_id) {
        return Ok(());
    }
    let dir = std::env::var("OUTPUT_DIR").expect("OUTPUT_DIR must be in .env");
    if let (Some(message), Some(chat_id)) = (ctx.message(), ctx.chat_id()) {
        if let Some(audio) = &message.audio {
            let name = audio.file_name.as_ref().unwrap();
            let file_id = audio.file_id.clone();
            let file = ctx.bot.get_file(file_id).await?;

            let bytes = ctx.bot.download_file(&file.file_path.unwrap()).await?;
            let save_path = PathBuf::from(&dir).join(format!("{name}"));

            tokio::fs::create_dir_all(&dir).await?;
            tokio::fs::write(&save_path, &bytes).await?;
            ctx.bot
                .send_message(chat_id, format!("File Saved {name} !"))
                .await?;
        }
    }
    Ok(())
}
