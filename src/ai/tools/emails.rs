//! AI tools for the current user's connected email accounts.
use serde_json::{json, Value};
use uuid::Uuid;
use crate::{ai::registry::{AiToolDefinition, MailToolContext}, context::RequestContext, error::AppError, mail::{provider::MailIndexStrategy, MailAccountRef, MailAddress, MailMessageQuery, MailSendRequest}};

pub(super) fn definitions() -> Vec<AiToolDefinition> {
    vec![
        AiToolDefinition{name:"list_email_accounts".into(),description:"Lists the current user's connected email accounts.".into(),parameters:json!({"type":"object","properties":{},"required":[]})},
        AiToolDefinition{name:"list_email_folders".into(),description:"Lists folders for one of the current user's email accounts.".into(),parameters:json!({"type":"object","properties":{"account_uuid":{"type":"string"}},"required":["account_uuid"]})},
        AiToolDefinition{name:"search_emails".into(),description:"Searches the user's emails by text, sender, recipient, folder, date, unread status and attachments. If several accounts exist, specify account_uuid.".into(),parameters:json!({"type":"object","properties":{"account_uuid":{"type":"string"},"search":{"type":"string"},"from":{"type":"string"},"to":{"type":"string"},"participant":{"type":"string"},"folder_id":{"type":"string"},"after":{"type":"string"},"before":{"type":"string"},"unread_only":{"type":"boolean"},"has_attachments":{"type":"boolean"},"limit":{"type":"integer","minimum":1,"maximum":50}},"required":[]})},
        AiToolDefinition{name:"get_email".into(),description:"Reads the complete content and attachment metadata of an email.".into(),parameters:json!({"type":"object","properties":{"account_uuid":{"type":"string"},"message_id":{"type":"string"}},"required":["account_uuid","message_id"]})},
        AiToolDefinition{name:"list_email_drafts".into(),description:"Lists saved drafts for one of the user's connected email accounts.".into(),parameters:json!({"type":"object","properties":{"account_uuid":{"type":"string"}},"required":["account_uuid"]})},
        AiToolDefinition{name:"save_email_draft".into(),description:"Saves or updates an email draft without sending it. Provide draft_uuid to update an existing draft; omit it to create a new one. This tool never sends email.".into(),parameters:json!({"type":"object","properties":{"account_uuid":{"type":"string"},"draft_uuid":{"type":"string"},"to":{"type":"array","items":{"type":"string"}},"subject":{"type":"string"},"body_text":{"type":"string"}},"required":["account_uuid"]})},
        AiToolDefinition{name:"send_email".into(),description:"Sends an email. Requires explicit user approval before sending.".into(),parameters:json!({"type":"object","properties":{"account_uuid":{"type":"string"},"to":{"type":"array","items":{"type":"string"}},"cc":{"type":"array","items":{"type":"string"}},"bcc":{"type":"array","items":{"type":"string"}},"subject":{"type":"string"},"body_text":{"type":"string"},"body_html":{"type":"string"}},"required":["account_uuid","to","subject","body_text"]})},
        AiToolDefinition{name:"reply_email".into(),description:"Replies to an email in its original thread. Requires explicit user approval.".into(),parameters:json!({"type":"object","properties":{"account_uuid":{"type":"string"},"message_id":{"type":"string"},"body_text":{"type":"string"},"body_html":{"type":"string"}},"required":["account_uuid","message_id","body_text"]})},
    ]
}
fn arg<'a>(v:&'a Value,k:&str)->Result<&'a str,AppError>{v.get(k).and_then(Value::as_str).filter(|s|!s.trim().is_empty()).ok_or_else(||AppError::Validation(format!("{k} is required")))}
fn addresses(v:&Value,k:&str)->Result<Vec<MailAddress>,AppError>{v.get(k).and_then(Value::as_array).ok_or_else(||AppError::Validation(format!("{k} must be an array")))?.iter().map(|v|{let email=v.as_str().filter(|s|s.contains('@')).ok_or_else(||AppError::Validation(format!("Invalid email in {k}")))?;Ok(MailAddress{name:None,email:email.into()})}).collect()}
async fn account(m:&MailToolContext,c:&RequestContext,s:&str)->Result<MailAccountRef,AppError>{let id=Uuid::parse_str(s).map_err(|_|AppError::Validation("Invalid account_uuid".into()))?;let a=m.account_service.get(id,c).await?;Ok(MailAccountRef{uuid:a.uuid,provider_id:a.provider_id})}

pub(super) async fn execute(m:&MailToolContext,c:&RequestContext,name:&str,a:&Value)->Result<Value,AppError>{
 match name{
 "list_email_accounts"=>{let accounts=m.account_service.list(c).await?;Ok(json!({"accounts":accounts.into_iter().map(|a|json!({"uuid":a.uuid,"provider_id":a.provider_id,"name":a.name,"email":a.email,"status":a.status})).collect::<Vec<_>>()}))},
 "list_email_folders"=>{let account=account(m,c,arg(a,"account_uuid")?).await?;Ok(json!({"folders":m.mail_service.folders(&account,c).await?}))},
 "search_emails"=>{
  let accounts=m.account_service.list(c).await?;
  let selected=if let Some(id)=a.get("account_uuid").and_then(Value::as_str){account(m,c,id).await?}else if accounts.len()==1{MailAccountRef{uuid:accounts[0].uuid,provider_id:accounts[0].provider_id.clone()}}else if accounts.is_empty(){return Ok(json!({"items":[],"message":"No email account connected."}))}else{return Ok(json!({"accounts_required":accounts.into_iter().map(|a|json!({"uuid":a.uuid,"email":a.email,"name":a.name})).collect::<Vec<_>>()}))};
  let q=MailMessageQuery{search:a.get("search").and_then(Value::as_str).map(str::to_owned),from:a.get("from").and_then(Value::as_str).map(str::to_owned),to:a.get("to").and_then(Value::as_str).map(str::to_owned),participant:a.get("participant").and_then(Value::as_str).map(str::to_owned),folder_id:a.get("folder_id").and_then(Value::as_str).map(str::to_owned),after:a.get("after").and_then(Value::as_str).map(str::to_owned),before:a.get("before").and_then(Value::as_str).map(str::to_owned),unread_only:a.get("unread_only").and_then(Value::as_bool).unwrap_or(false),has_attachments:a.get("has_attachments").and_then(Value::as_bool),limit:Some(a.get("limit").and_then(Value::as_u64).unwrap_or(20).clamp(1,50) as u16),..Default::default()};
  let page=if m.mail_service.index_strategy(&selected)?==MailIndexStrategy::Native{match m.mail_service.search_provider(&selected,q.clone(),c).await?{Some(p)=>p,None=>m.mail_service.messages(&selected,q,c).await?}}else{m.search_service.search(selected.uuid,q).await?};
  Ok(json!({"account_uuid":selected.uuid,"items":page.items,"next_page_token":page.next_page_token,"total_estimate":page.total_estimate}))
 },
 "get_email"=>{let account=account(m,c,arg(a,"account_uuid")?).await?;let message=m.mail_service.message(&account,arg(a,"message_id")?,c).await?;Ok(serde_json::to_value(message).unwrap_or(Value::Null))},
 "list_email_drafts"=>{
  let account=account(m,c,arg(a,"account_uuid")?).await?;
  let drafts=m.draft_service.list(account.uuid,c).await?;
  Ok(json!({"drafts":drafts}))
 },
 "save_email_draft"=>{
  let account=account(m,c,arg(a,"account_uuid")?).await?;
  let to=if a.get("to").is_some(){addresses(a,"to")?}else{vec![]};
  let draft_uuid=a.get("draft_uuid").and_then(Value::as_str).map(Uuid::parse_str).transpose().map_err(|_|AppError::Validation("Invalid draft_uuid".into()))?;
  let request=MailSendRequest{to,cc:vec![],bcc:vec![],subject:a.get("subject").and_then(Value::as_str).unwrap_or_default().to_owned(),body_text:a.get("body_text").and_then(Value::as_str).map(str::to_owned),body_html:None,reply_to_message_id:None,thread_id:None,attachments:vec![]};
  let draft=m.draft_service.save(account.uuid,draft_uuid,request,c).await?;
  Ok(json!({"draft":draft}))
 },
 "send_email"=>{
  let account=account(m,c,arg(a,"account_uuid")?).await?;let to=addresses(a,"to")?;if to.is_empty(){return Err(AppError::Validation("At least one recipient is required".into()))}
  let req=MailSendRequest{to,cc:if a.get("cc").is_some(){addresses(a,"cc")?}else{vec![]},bcc:if a.get("bcc").is_some(){addresses(a,"bcc")?}else{vec![]},subject:arg(a,"subject")?.into(),body_text:a.get("body_text").and_then(Value::as_str).map(str::to_owned),body_html:a.get("body_html").and_then(Value::as_str).map(str::to_owned),reply_to_message_id:None,thread_id:None,attachments:vec![]};
  let r=m.mail_service.send(&account,req,c).await?;Ok(json!({"sent":r.accepted,"saved_to_sent":r.saved_to_sent,"message_id":r.message_id,"thread_id":r.thread_id}))
 },
 "reply_email"=>{
  let account=account(m,c,arg(a,"account_uuid")?).await?;let original=m.mail_service.message(&account,arg(a,"message_id")?,c).await?;
  let recipient=original.reply_to.first().or(original.summary.from.as_ref()).cloned().ok_or_else(||AppError::Validation("Original email has no reply recipient".into()))?;
  let subject=original.summary.subject.unwrap_or_default();let subject=if subject.to_ascii_lowercase().starts_with("re:"){subject}else{format!("Re: {subject}")};
  let req=MailSendRequest{to:vec![recipient],cc:vec![],bcc:vec![],subject,body_text:a.get("body_text").and_then(Value::as_str).map(str::to_owned),body_html:a.get("body_html").and_then(Value::as_str).map(str::to_owned),reply_to_message_id:Some(original.summary.id),thread_id:original.summary.thread_id,attachments:vec![]};
  let r=m.mail_service.send(&account,req,c).await?;Ok(json!({"sent":r.accepted,"message_id":r.message_id,"thread_id":r.thread_id}))
 },
 _=>Err(AppError::Validation(format!("Unknown email tool: {name}")))
 }
}
