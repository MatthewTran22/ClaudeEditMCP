//! A tiny MCP client, to try a personal link without Claude:
//! cargo run --example ask -- <link>                    shows the tools
//! cargo run --example ask -- <link> execute "return 1"
use anyhow::Result;
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ContentBlock};
use rmcp::transport::StreamableHttpClientTransport;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(link) = args.first() else {
        anyhow::bail!("Give a personal link.")
    };
    let client = ().serve(StreamableHttpClientTransport::from_uri(link.as_str())).await?;
    if let [_, tool, input] = args.as_slice() {
        let field = if tool == "search" { "query" } else { "code" };
        let arguments = serde_json::json!({ field: input })
            .as_object()
            .cloned()
            .unwrap_or_default();
        let result = client
            .call_tool(CallToolRequestParams::new(tool.clone()).with_arguments(arguments))
            .await?;
        println!(
            "[{}]",
            if result.is_error == Some(true) {
                "problem"
            } else {
                "ok"
            }
        );
        for part in result.content {
            match part {
                ContentBlock::Text(t) => println!("{}", t.text),
                ContentBlock::Image(i) => {
                    println!("(a picture, {} KB)", i.data.len() * 3 / 4 / 1024)
                }
                _ => {}
            }
        }
    } else {
        for tool in client.list_all_tools().await? {
            println!("{}: {}\n", tool.name, tool.description.unwrap_or_default());
        }
    }
    client.cancel().await?;
    Ok(())
}
