use wreq::Client;
use wreq_util::Emulation;

#[tokio::main]
async fn main() -> wreq::Result<()> {
    let client = Client::builder()
        .emulation(Emulation::Chrome149)
        .cookie_store(true)
        .build()?;

    let url = "https://www.ifood.com.br/api/v1/home/\
               ?latitude=-23.5505&longitude=-46.6333&channel=IFOOD";
    let resp = client
        .get(url)
        .header("accept", "application/json, text/plain, */*")
        .header("accept-language", "pt-BR,pt;q=0.9,en;q=0.8")
        .header("referer", "https://www.ifood.com.br/")
        .send()
        .await?;

    println!("status {}", resp.status());
    let body = resp.text().await?;
    println!("{}", &body[..body.len().min(600)]);
    Ok(())
}
