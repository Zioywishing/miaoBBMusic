# 0.4.0 页面、状态与宿主边界

基准为 beta 的 `d79254e09c6fc372483a9ad7da3a8c3c9cc629d5`。下表说明生产调用路径和检查位置。验收状态以同一候选采集的记录为准。

## 一棵树的更新

[main.ts](../app/main.ts) 注册入口，[App.ts](../app/App.ts) 组装作用域，持有一个主业务 VM。App 创建 PageFrame、当前页、离场画面、常驻导航、加载条、弹层和提示。离场层使用不可交互的冻结画面。全屏、系统画中画、解码、输入法组合文本和采样时钟归宿主。插件的隔离 VM 不能访问主应用的节点或状态。

[MainLayout](../app/layouts/MainLayout.ts) 在 Signals 批次中提交画面事实。页面工厂由[注册表](../app/router/pages.ts)选择，局部模型按挂载范围创建。Show 按需挂载，For 用组件标识复用同页节点。滚动偏移使用 LIM 的槽，手势和每帧时钟不进入页面决策。原生只在指定的空控件下建子树。退出时注销挂载、动作和槽。图片、视频、文本测量、可视窗口以及有原生手势或专用动画的部件仍由 Rust 绘制。

例子是设置首页的屏蔽规则数量。账户快照变化后，Settings 重算链接值，ActionList 按目标保持单元格。变化的右侧标签重新测量，外观图标和点击节点保留。真实引擎测试 `settings_links_survive_neighbor_data_changes_and_unregister_on_section_exit` 检查原生后代、绑定、点击导航及旧节点失效。另见 `blocklist_edits_keep_sibling_paint_and_binding_until_the_page_retires`。有独立槽和手势的瞬时原生图层仍会在重建时重新挂接，不能由上述两项推出所有控件均做了增量更新。

## 路由与组件

下列页面名对应 `app/pages/<页面名>/index.ts`。同页刷新保留匹配的页面实例，压栈保留控件与滚动锚点，返回恢复对应句柄，替换和淘汰释放旧实例。登录身份更换会撤销旧回包资格。表中列出额外的作用域和原生工作。检查列是用例入口，未表示所有分支都已验收。

| 路由与入口 | TS 结构和写入者 | 原生控件与资源 | 检查入口 |
|---|---|---|---|
| home · Home | Feed、分类、TileGrid、结尾。查询地址归 Router，持久化分类归 Settings | 横向栏、网格窗口、封面 | catalog、tiles、home-refresh |
| ranking · Ranking | Feed、榜单、周次摘要和播放入口。榜单与期号随地址 | 胶囊、期号测量、网格 | tiles、catalog |
| search · Search | SearchBar、SearchFilters、SearchHistory、SearchSuggestions、SearchResults。页面持有开合，建议按编辑版本取消。SearchContents 在搜索栏下共用入场层 | 热词测量、水平窗口、IME 和焦点 | receipts.test、filter_probe、search-ime |
| following · Following | 访客门、吸顶关注栏、动态流。关注账号与帖子展开分开管理 | 吸顶位移、图文流 | following、community |
| messages · Messages | Inbox 维护账号未读、系统回执。MessageCenter 分别挂载登录门、消息提示、栏目、骨架与内容 | 吸顶栏和长列表排版 | receipts.test、messages_reply_jump、failed_receipt |
| me · Me | 身份卡、快捷 ActionList、最近观看、设置 ActionList | 头像、矢量图标、最近观看网格 | me_opens_a_settings_section |
| detail · VideoDetail | PlayerLayout、信息、选集、评论、字幕和推荐。视频身份改变销毁详情面板 | 舞台、折叠和长列表测量 | watch_tabs_share_collapse、filter_probe |
| player · Player | 复用 PlayerLayout。播放意图、轨道、队列独立于页面 | 播放帧、全屏、画中画、系统音频焦点 | native_stage_play、watch、lifecycle |
| live · Live | 分区、关注、访客门或房间舞台与聊天。房间控制按房间失效 | 房间连接、弹幕增量、视频 | live_chat、android_fixture_live |
| space · Space | 资料、资料异常、页签、排序、隐私、投稿、动态、收藏夹与关系抽屉。简介与展开按用户归属 | 资料测量、关系窗口 | space_errors_mount_independently、catalog、community |
| groups · Groups | 错误区、分组、成员或指派。选择按目标用户与组归属 | 列表和原生编辑文档 | catalog、community |
| collection · Collection | 资料、合集视频、简介展开 | 封面和网格 | catalog、collection |
| dynamic · Dynamic | DiscussionLayout、图文、侧栏或移动讨论、回复栏 | 图文排版、评论窗口 | community、discussion |
| article · Article | 注册到 dynamic 的文章别名，复用 DiscussionLayout 并选择文章标题 | 长文、配图与评论 | catalog、community |
| comments · Comments | 独立讨论栏和标题栏，按对象与评论类型隔离 | 回复窗口、表情和光标 | watch_drafts、community |
| image · Image | Lightbox 与当前图片索引。离开恢复原讨论位置 | 平移、缩放、旋转、转场位图 | comment_gallery、gallery |
| favorites · Favorites | Shelf、文件夹、本地与云端、追番日历或选择器。选择草稿按视频和端区分 | 虚拟列表、SQLite 及云请求 | picker、library_window、compat |
| later · WatchLater | Shelf 顶栏和稍后看列表，关联收藏页的返回路径 | 视窗、封面、写入 | later_keeps、tile_menu |
| history · History | Shelf、云端和本地历史。筛选与分页按地址恢复 | 日期分组、历史存储 | library、compat |
| downloads · Downloads | StorageAndTasks 组合容量、限额控件、筛选、空态与任务窗口。批选、取消与结果归 Downloads | 真实任务、互斥及写前复核 | task_filter_hits、download_batch、downloads_supports |
| login · Login | LoginContents 用 For 切换身份、ActionList、退出或二维码的标题、说明、图像、错误与操作。登录代次保护换码与退出 | 凭据、二维码像素和请求 | login_tree_replaces_qr_actions、returning_to_a_waiting_qr |
| settings · Settings | 账户卡、ActionList、外观、设置控件、屏蔽、按键、诊断。分区切换销毁局部编辑 | 控件测量、数据库事务和安装能力 | settings_compatibility、settings_ui |
| plugins · Plugins | Packages、导入或预览、标题、错误、列表与空态和抽屉共用 Catalog | 包、签名、版本、隔离会话 | plugins.test、extensions、prism |
| plugin · Plugin | PackageBody 和抽屉共用 packageSections 选择面板、参数、任务、模型、警告和管理操作。无安装项时使用目录 | 独立面板、模型、原生任务和处理器 | Detail.test、extension_panel、check-mbx |

个人空间的资料与合集对象、直播分类及榜单期号列表作为只读资源随请求传递。目标身份决定是否借用资料。地址中同名的资料对象不能替换已验证的资料。页面只收到需要的布尔值、条数和十进制总数。原生按资料错误与列表错误的独立标识绑定重试，不匹配本地化文案。

## 写入、失效与副作用

- [createOwners](../app/createOwners.ts) 只连接会话、领域所有者与销毁操作。Session 使用账号代次和读取序号筛掉旧页、二维码和快照。Settings 保留已确认值与按序暂存的写入。失败时重新在已确认值上应用其余补丁。不可逆的停播只读取确认后的策略。`src/app/session.rs` 串行执行持久化。测试包括账号 ABA、嵌套偏好、跨入口并发和 SQLite 拒写后继续播放。首页的分类请求只在对应写入成功后启动，见 `category_failure_prevents_the_home_request_and_retry_can_commit`。
- CurrentRoute 记录地址、加载与追加进度。PageScopes 保存页面实例。取消后拒绝动作，最多保留 32 个栈句柄。控件动作使用显式意图，页面投影和媒体抽屉投影分开。原生仍缓存可读展示值，处理命中代次、条目键和回包路由。页面关闭不结束媒体会话。
- Commands 与键盘策略产生命令，通知和对话框按票据决定父抽屉恢复和撤销有效期。Writes 记录待提交操作及乐观字段，失败只撤销本次写入。原生执行事务、任务、滚动或平台回执。账户替换清理旧草稿、通知、读取、写入、下载批次和插件确认。
- [Dialog](../app/components/Dialog.ts) 用 Show 区分每次确认和输入，For 组装按钮，LimText 显示标签。通知所有者在命令阶段只更新票据，等引擎释放旧挂载后再随画面批次发布。矩阵与透明度槽归常驻弹层，宿主在原生时钟上采样。标题可含私有内容，留在原生子树。见 `dialog_scope_survives_exit_paint_but_cannot_accept_a_late_press`。
- 视频卡片和媒体库菜单共用 [menu](../app/features/videoCard/menu.ts) 的顺序和意图。CardMenus 按有限的来源、能力和移除类别缓存无身份的模板，填入当前行原生载荷与确认。
- 收藏选择按本地与云端分别保存变更，渲染读取不取得草稿所有权。提交只发送增删差异。讨论按视频、对象、根评论及回复目标管理草稿，发送失败保留编辑，旧目标的回包不能提交新编辑。文本字节、选区和预编辑仍存放于原生文档。
- Player 决定起播、复用和媒体代次。QueueController 管理列表、模式、历史、练习和自动连播，详情读取轻量摘要。选集在详情和抽屉复用 selection。Tracks 按媒体版本验证歌词编辑与导出。播放后端只提供帧、时间、资源及可用能力。
- Documents 和 Updater 分别按选择与安装票据消费结果，平台保留路径、文件句柄和校验。插件管理只面向 [MBX 3](mbx-0.4.0.md)。宿主原生 ABI 和签名域分开管理。SDK 选曲还校验队列修订号，账号或安装变化取消旧确认。

## 复核方法与局限

`tests/refactor/ownership.py` 记录代码位置和语法解析缺口，`tests/test_vm_contract.py` 检查导入方向及桥接面。`tests/refactor/filter_probe.py` 在隔离目录向 TS 新增筛选栏、移动评论入口、改变显式队列的自动切换规则。只在测试模块增加观察代码。正式产品不携带实验规则。

原生仍有部分列表行、专用弹层、插件操作绑定和播放控件的业务组合及本地化文案。部分实时部件仍依赖原生重建。页面卸载、真实服务、设备、像素差分和性能须分别核查。这里列出的挂载点与用例不能替代这些验收。

### 读写入口的补充记录

| 作用域 | 唯一写入与派生 | 原生资源、拒绝条件和释放 | 回归入口 |
|---|---|---|---|
| 搜索、推荐与榜单 | Search 的筛选模型维护展开状态。地址经 Router 恢复，标签、重置、分类及期号菜单由 TS 生成。分类写入经过 Settings | 后台只取请求数据。搜索桥用生成的有限契约验证字段，选择期号只改目标身份。放弃未完成的载入会释放接收端 | filter_probe、search_restores_history、category_failure |
| 讨论和选集动作 | commands 按语义区分切排序、翻页、换列表和重试。挂载范围接受后才能重置滚动和触发补取 | 原生比对游标，拒绝上一批不匹配的继续请求。游标内容不发给命令分类器 | commands.test、owners.test、watch_append |
| 字幕和章节 | 主播放器和抽屉共享同一次更新的 TrackView，详情借用队列只读切片。弹幕样式由轨道控制器修改，抽屉从数值生成菜单 | 轨道不再追加到目录页。字幕、章节和弹幕分别投影，未挂载字幕的详情页不建立逐行歌词。原生处理时间、翻译对齐、滑动采样和词句窗口 | subtitle_rows_preserve、list_modes_and_insert_next、danmaku_picker_uses_current、drawer.test |
| 更新和安装 | createUpdater 按检查、下载、安装票据推进状态，派生命令、按钮和提示。关闭时撤销后续回执资格 | UpdateDialog 持有原生资源与界面投影，退出帧沿用最后投影。下载进度、包校验、权限和系统操作保留在平台侧 | update.test、install_apk、update_dialog |

通用页面与轨道均已移除 Block。[createTracks](../app/stores/player/tracks.ts) 用信号维护选择与样式开合，切换媒体时重新初始化。[trackPanel](../app/features/playback/trackPanel.ts) 决定面板控件、文字和操作。原生 [panel.rs](../src/tracks/panel.rs) 负责针对当前轨道数据的控件投影与失效，[lyrics.rs](../src/tracks/lyrics.rs) 核对修订和当前媒体，文件内容与本地路径留在宿主。命中区仍通过 Action 关联宿主资源。

消息页的 [Guest](../app/pages/Messages/components/Guest.ts) 由 LIM 节点、文字、图标与登录按钮组成。账号回执由 Inbox 在页面可见和恢复缓存时判断。真实引擎测试 `message_guest_button_and_native_icon_survive_relayout_and_expire_together` 验证无关提示出现时图标后代与按钮仍可用，跳转后两者均失效。收藏页由 TS 按当前分区和账号选择访客入口。

[路由缓存](../app/router/cache.ts) 管理匹配身份及返回时恢复的栏位。榜单实际入口测试 `ranking_route_keeps_all_board_targets_weekly_menu_and_back_stack` 从榜单地址检查各栏、周刊菜单与返回。空地址播放页在收到非视频内容后应显示重试，`empty_player_address_exposes_retry_after_feed_completion_and_after_retry` 覆盖初次加载与再次点击。

### 从页面信号到挂载控件

[关注分组](../app/pages/Groups/membership.ts)为当前地址建立成员选择模型。接收端只读取有符号十进制分组编号、目标身份和已保存成员关系。开关发出单个编号，模型拒绝越域操作，用 Signal 保存草稿，computed 计算默认分组互斥、已选项和保存集合。压栈保留实例，切换成员隔离选择，列表和已存关系改变时重算。返回、换账号和弹出使用页面作用域的恢复及销毁路径。

[MainLayout](../app/layouts/MainLayout.ts) 在同一批次把模型与地址交给当前树，避免路由已切换而离场画面仍在采集时换掉旧节点。分组列表读取已提交的可见行，原生只处理开关动画、命中和有符号整数校验。测试 `group_switches_update_the_mounted_page_without_reloading_or_editing_its_address` 通过真实 LIM 命中勾选、重置和取消，检查页面子节点、地址与加载代次不变。`follow_groups_preserve_special_ids_and_protect_system_groups` 沿控件绑定执行保存及回读。

- 搜索卡片使用 [SearchResults](../app/pages/Search/components/SearchResults.ts) 的模板。列表保留原始字段，用户、直播和番剧入口传目标编号。搜索链接继续由宿主解析及校验。
- 关注与空间动态只保留可见行及绑定。屏蔽的原帖内容在保存列表前剔除。个人空间的屏蔽入口与提示由页面生成。解除屏蔽回执必须匹配当前资料的编号。直播分区选择由当前地址和可用编号派生，更新期间可继续显示共享栏。
- 详情、图文和评论取消了与真实控件并存的第二套行列表。目录加载器仍负责取得原始正文、游标与原生媒体资源。详情摘要仅在相应面板请求，按当前分 P 核对回包。下载入口由播放布局按当前上下文选择。

### 消息与历史记录的可见行

- 消息中心的 [links](../app/features/inbox/links.ts) 在主 VM 上分别为正文、缩略图、头像和回复选择目标。每批至多 64 行，只使用类型、参与者数量和若干目标字段是否可用。原生按相同行号绑定原始标识和正文，保留视频评论根、相册对象与动态 ID 的区别。翻页连同绑定一起追加，账号切换撤销请求。乐观更新日志只改命中的消息目标，标签和下一次点击都读取同一条记录。真实引擎用例从已挂载的命中区发起点赞和回复，覆盖失败回滚和直达楼中楼。
- 历史页按角色组合工具栏和历史列表，稍后再看组合筛选栏和视频列表，访客可单独挂载登录提示。顶栏的切页目标直接由 Shelf 指定。历史页负责云端开关、错误重试、搜索条件及分组标题，稍后再看负责计数、清理菜单和空态恢复。组内本地日期换算、文字测量、横向动画和网格可视窗口由原生执行。
- 列表的持久数据仍在宿主，TS 的条目规则产生目标、筛选与移除类型。宿主的绑定与完整数据列对齐。隐藏行不会挤占删除目标，翻页追加和移除均保持对应关系。相关端到端测试为 `later_hidden_rows_remain_aligned_after_removal_and_return_to_all` 和 `local_and_cloud_progress_use_the_correct_media_identity`。个人页的最近观看复用同一播放目标，不另建一份行列表。

### 收藏、播放面板与跨页写入

- [收藏实例](../app/pages/Favorites/model.ts)按页面维护搜索和排序，computed 与当前实例的投影直接驱动控件。订阅栏、日历和列表由 [subscriptions](../app/pages/Favorites/subscriptions.ts) 选择。实际载入的收藏夹标识同时用于后续查询、展示和写入回执，原生把行命中与原始位置绑定，非法行不改变同级索引。见 missing_cloud_folder_uses_the_loaded_target_for_actions_and_queries、favorite_receipt_preserves_invalid_siblings_and_rejects_different_folders。
- [Relations](../app/stores/writes/relations.ts) 记录每次写操作实际改动的单元格。写入、账号、媒体和行身份限制适用范围，每次至多处理 64 个目标。失败只恢复值仍等于本次预写结果的字段，区分无字段、空值和字符串表示的大整数。原生保留与页面资源相连的行，按标识投影和应用差异。
- 播放布局接收独立的封面资源。详情和抽屉共用 [selection](../app/features/episodes/selection.ts)，保留仅有分 P 与队列时的折叠差异。[queuePanel](../app/features/playback/queuePanel.ts) 生成排序、清空、倒计时、加载反馈、循环与书签操作的可见条件。QueueController 持有播放会话和队列，Rust 绑定当前行和书签标识、采样位置及命中几何。见 drawer.test.ts 及真实引擎用例 drawer_binds_queue_rows_and_expires_bookmark_actions_with_the_media_session。

### 常驻导航与临时提示

[Chrome](../app/layouts/Chrome.ts) 持有四项导航及页面相关的顶栏、安全区、小窗和队列预览规则。构建时按地址生成不可变的布局数据供宿主的触摸、惯性滚动和转场采样共用。评论编辑器、直播和点播弹幕输入、普通输入及确认框共用一次布局选择。输入法文本、原生编辑连接和光标几何留在宿主。队列恢复的开关可预览，休眠卡片、载入和退出时的写入只读已确认策略。

[Session](../app/stores/session/index.ts) 用账号代次及拒绝修订号派生过期状态。[SessionBanner](../app/layouts/SessionBanner.ts) 只在壳层更新阶段接收投影，使用 Show、LimNode 和 LimText 组织提示及两个按钮。新修订替换旧的两个命中。关闭和切账号立即撤销绑定，退场只保留显示。宿主继续采样原有位移与透明度槽。回归见 `session_banner_keeps_its_nodes_and_expires_both_hits_on_dismiss_or_account_change`、`dialog_scope_survives_exit_paint_but_cannot_accept_a_late_press`、`Chrome.test.ts` 和 `session.test.ts`。

### 页面叠放、轨道设置与抽屉

[RouteSheets](../app/layouts/RouteSheets.ts) 在常驻层和弹窗之间按实例挂载图片查看器与关系抽屉。页面栈提供位置，原生按保留的页面资源提供身份、所属账号是否相符以及转场阶段。路由分类从 [sheetRoutes](../app/router/routes.ts) 生成，输入和转场采样复用。只有最底层关系面板绘制遮罩，只有活动层和进场层接收命中。退场层在末帧移除。真实引擎回归 `sheet_stack_keeps_the_parent_lease_and_retires_the_outgoing_hit_first` 检查父层原生子节点、子层退场与卸载，嵌套返回另见 `dual_layer_dialog_motion_keeps_parent_drawer_opaque_and_slides_from_edges` 和 `thread_gallery_reverses_midflight_and_keeps_the_reply_open`。

[Settings](../app/stores/settings/index.ts) 在一次投影中提供轨道、搜索历史、队列和迷你栏的显示值。轨道切换直接查询同一作用域。提交前的预览和保存后的停播策略分开。测试 `opening_a_part_observes_the_owner_while_a_subtitle_write_is_outstanding` 比较两次切分 P 后的轨道、SQLite 已确认设置和失败回滚。字幕查询阈值、偏移量显示、场景菜单、保存和覆盖、临时直通、插件排序动作由 [抽屉](../app/features/playback/drawer.ts) 和 [轨道](../app/features/playback/trackPanel.ts) 生成。场景内容及文件路径留在宿主，菜单根据当前原生资源绑定。

[Groups](../app/pages/Groups/index.ts) 按所属用户、成员和分组事实选择标题、开关、创建与提交、列表、空态、追加和骨架。每个部分在页面内独立挂载。上次请求的成员关系不属于当前目标时只显示标题。宿主在绑定和提交时校验有符号编号，保存操作只接受本次选择。

### 回执身份、分集选择与原生挂载点

- [评论请求](../app/features/discussion/requests.ts) 依次判断正文和入口的评论对象。原生投影区分未提供编号和已经提供但不能用作评论对象的编号。后者终止回退，避免借用另一个对象的数字编号。相册通知明确指定的类型 11 和编号一起使用。回归见 `dynamic_invalid_article_subject_cannot_borrow_the_list_comment_id` 与 `social_album_comments_keep_identity_and_never_replace_article_mutations`。
- [抽屉](../app/features/playback/tray.ts) 中的分集草稿属于当前媒体，通过 [下载域](../app/stores/downloads/index.ts) 的 pickDownload 操作变更。行只绑定本项、来源和模式。激活时原生检查当前视频、分 P、抽屉、互斥任务和可用项，向主 VM 传入合计最多 64 个候选或已选编号。切媒体时销毁草稿。已确认的批次由下载域和原生执行器持有，关闭抽屉不会撤销已发出的请求。回归见 `download_hit_uses_the_live_drawer_and_never_replaces_an_intervening_pick`。
- [播放菜单和连播提示](../app/features/playback/controls.ts) 决定控件与动作顺序。直播控件和选项共用 [画质定义](../app/features/playback/quality.ts)。设置中的零表示自动，播放中的零表示原画，流自带的标签仍由原生资源提供。
- [分组页面](../app/pages/Groups/index.ts) 用 For 为每个分组提供文字与操作挂载点。开关根据 [成员模型](../app/pages/Groups/membership.ts) 的 computed 结果更新。真实引擎回归 `group_switches_update_the_mounted_page_without_reloading_or_editing_its_address` 除了检查地址、保存内容和挂载点，也检查原生根节点、命中 ID 跨勾选保留和离页销毁。原生只恢复本次访问过的静态挂载点的绑定。

### 详情、媒体库和直播的更新路径

- [设置](../app/stores/settings/index.ts)的 reading 派生值向[详情](../app/features/playback/watch.ts)和独立评论区提供同一份偏好。队列已启动时以其当前连播值为准。详情按钮和手动续播保留各自的未设置默认值。独立评论区的只读方案按 Scene 缓存，设置回执或乐观修改会使其失效，账号更换会释放它。回归见 [workflows.test.ts](../app/features/workflows.test.ts)。
- [选集](../app/features/episodes/filters.ts)定义可用筛选栏、文案和出现阈值。详情页的查询跟随页面实例，抽屉查询跟随媒体会话。切换分区只清除合集筛选。原生执行输入、排版和窗口过滤。
- [云收藏与稍后再看](../app/features/library/availability.ts)在接收批次时决定失效项。云收藏需要 BV，稍后再看允许其他视频 ID。观看历史和本地收藏使用来源提供的失效位。卡片命中与批量播放使用同一份可用性，原生不在滚动时重新请求决策。回归见 `availability_is_bound_once_for_display_and_bulk_play_across_batches`。[媒体库工具栏](../app/features/library/Shelf.ts)在组合页面时读取设置域的队列开关，写入失败时一同回退。
- [直播间](../app/pages/Live/chat.ts)在房间实例内创建简介展开和回到底部两个信号。主布局读取 binding.project，原生不再通过路由字段回填这两个信号。进栈保存、返回恢复，换房和清理账号后新建。聊天区根据登录和发送状态生成操作，原生持有消息、滚动范围和连接资源。回归见 [chat.test.ts](../app/pages/Live/chat.test.ts)。
- [图片查看](../app/features/community/photo.ts)给独立页面和叠层提供相同的菜单、翻页和错误提示。原生只为当前图片可用的公开地址绑定复制操作，拒绝本机代理链接。叠层退场时立即停止交互，末帧释放挂载。回归见 `copy_targets_the_current_public_original_or_the_source_post_never_the_proxy`、`sheet_stack_keeps_the_parent_lease_and_retires_the_outgoing_hit_first`。
