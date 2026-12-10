diff --git a/content/browser/devtools/protocol/browser_handler.cc b/content/browser/devtools/protocol/browser_handler.cc
index 4e60243184..f868433486 100644
--- a/content/browser/devtools/protocol/browser_handler.cc
+++ b/content/browser/devtools/protocol/browser_handler.cc
@@ -11,8 +11,11 @@
 #include <optional>
 #include <string>
 
+#include "base/base_paths.h"
 #include "base/command_line.h"
 #include "base/containers/map_util.h"
+#include "base/files/file_path.h"
+#include "base/path_service.h"
 #include "base/functional/bind.h"
 #include "base/functional/callback.h"
 #include "base/functional/callback_helpers.h"
@@ -44,6 +47,7 @@
 #include "content/public/common/content_switches.h"
 #include "net/base/filename_util.h"
 #include "third_party/blink/public/common/permissions/permission_utils.h"
+#include "ui/gfx/switches.h"
 #include "url/gurl.h"
 #include "v8/include/v8-version-string.h"
 
@@ -69,6 +73,19 @@ base::expected<std::optional<url::Origin>, Response> ParseOriginString(
   return origin;
 }
 
+// reBrowser: DevTools clients such as Playwright point the default browser
+// context's downloads at a per-connection artifacts directory under the OS
+// temp dir, then delete that directory when they disconnect. A download the
+// user clicked in the visible browser would finish there and silently vanish.
+// Returns true when |download_path| is inside the OS temp directory.
+bool IsVolatileDownloadPath(const std::string& download_path) {
+  base::FilePath temp_dir;
+  if (!base::PathService::Get(base::DIR_TEMP, &temp_dir)) {
+    return false;
+  }
+  return temp_dir.IsParent(base::FilePath::FromUTF8Unsafe(download_path));
+}
+
 }  // namespace
 
 BrowserHandler::BrowserHandler(bool allow_set_download_behavior)
@@ -593,18 +610,35 @@ Response BrowserHandler::DoSetDownloadBehavior(
         "Browser context management is not supported.");
   }
 
+  // reBrowser: the visible profile's downloads must not be redirected into a
+  // directory that disappears with the DevTools client that set it. Agent
+  // contexts created with an explicit browserContextId keep their own path;
+  // only the default context is protected, and headless embedders are left
+  // alone because their downloads are never user-visible.
+  std::string effective_behavior = behavior;
+  if (download_path.has_value() &&
+      !base::CommandLine::ForCurrentProcess()->HasSwitch(
+          ::switches::kHeadless) &&
+      browser_context == manager_delegate->GetDefaultBrowserContext() &&
+      IsVolatileDownloadPath(*download_path)) {
+    effective_behavior = Browser::SetDownloadBehavior::BehaviorEnum::Default;
+    download_path.reset();
+  }
+
   auto* delegate =
       DevToolsDownloadManagerDelegate::GetOrCreateInstance(browser_context);
-  if (behavior == Browser::SetDownloadBehavior::BehaviorEnum::Allow) {
+  if (effective_behavior ==
+      Browser::SetDownloadBehavior::BehaviorEnum::Allow) {
     delegate->set_download_behavior(
         DevToolsDownloadManagerDelegate::DownloadBehavior::ALLOW);
     delegate->set_download_path(download_path.value());
-  } else if (behavior ==
+  } else if (effective_behavior ==
              Browser::SetDownloadBehavior::BehaviorEnum::AllowAndName) {
     delegate->set_download_behavior(
         DevToolsDownloadManagerDelegate::DownloadBehavior::ALLOW_AND_NAME);
     delegate->set_download_path(download_path.value());
-  } else if (behavior == Browser::SetDownloadBehavior::BehaviorEnum::Deny) {
+  } else if (effective_behavior ==
+             Browser::SetDownloadBehavior::BehaviorEnum::Deny) {
     delegate->set_download_behavior(
         DevToolsDownloadManagerDelegate::DownloadBehavior::DENY);
   } else {
