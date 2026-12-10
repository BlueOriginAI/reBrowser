diff --git a/content/browser/devtools/protocol/devtools_download_manager_delegate.cc b/content/browser/devtools/protocol/devtools_download_manager_delegate.cc
index d4f4ef38cd..b7326e8ea5 100644
--- a/content/browser/devtools/protocol/devtools_download_manager_delegate.cc
+++ b/content/browser/devtools/protocol/devtools_download_manager_delegate.cc
@@ -174,5 +174,22 @@ download::DownloadItem* DevToolsDownloadManagerDelegate::GetDownloadByGuid(
   return download_manager_->GetDownloadByGuid(guid);
 }
 
+// reBrowser: this proxy replaces the browser's own download manager delegate
+// whenever a DevTools client (e.g. Playwright) calls
+// Browser.setDownloadBehavior. The base implementations are no-ops, so without
+// these forwarders "Show in folder" and opening the downloaded file silently
+// do nothing in the visible browser for the rest of the session.
+void DevToolsDownloadManagerDelegate::ShowDownloadInShell(
+    download::DownloadItem* download) {
+  if (original_download_delegate_)
+    original_download_delegate_->ShowDownloadInShell(download);
+}
+
+void DevToolsDownloadManagerDelegate::OpenDownload(
+    download::DownloadItem* download) {
+  if (original_download_delegate_)
+    original_download_delegate_->OpenDownload(download);
+}
+
 }  // namespace protocol
 }  // namespace content
