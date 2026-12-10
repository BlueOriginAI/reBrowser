diff --git a/content/browser/devtools/protocol/devtools_download_manager_delegate.h b/content/browser/devtools/protocol/devtools_download_manager_delegate.h
index c4e96749f7..7147aa99be 100644
--- a/content/browser/devtools/protocol/devtools_download_manager_delegate.h
+++ b/content/browser/devtools/protocol/devtools_download_manager_delegate.h
@@ -75,6 +75,8 @@ class DevToolsDownloadManagerDelegate
       content::DownloadOpenDelayedCallback callback) override;
   void GetNextId(content::DownloadIdCallback callback) override;
   download::DownloadItem* GetDownloadByGuid(const std::string& guid) override;
+  void ShowDownloadInShell(download::DownloadItem* download) override;
+  void OpenDownload(download::DownloadItem* download) override;
 
  private:
   friend class base::RefCounted<DevToolsDownloadManagerDelegate>;
