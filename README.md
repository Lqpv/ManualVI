# manualVI

[العربية](#العربية) | [English](#english)

<div dir="rtl">

## العربية

مود قير عادي (يدوي) بست سرعات لـ **larp** و **VODKA** (GTA VI، نسخة إكس بوكس **1.0.2.1**). ينحط كملف DLL في
مجلد المودات مثل المنيوهات: `Larp\mods` في larp، ومجلد `mods` اللي جنب `vodka.exe` في VODKA. ومعه تعديلات على
القيادة وعداد للقير.

### برنامج ManualVI

نزّل **`ManualVI.exe`** بس من صفحة الإصدارات (Releases) وشغّله. البرنامج فيه كل مميزات المود وأزراره، ومنه تثبّت المود
أو تحذفه وتفتح السجل. ينزّل المود بنفسه من GitHub، ويتأكد إنه نفس اللي في GitHub (SHA-256)، ويثبّته في مجلد مودات larp أو VODKA.
وكل ما تفتحه يتحقق إذا فيه نسخة جديدة من المود أو من البرنامج نفسه، وإذا فيه يسألك ويحدّث. سكّر اللعبة قبل التثبيت.

في صفحة **العداد** تختار شكل عداد القير (عدادين، دائري، رقمي، رياضي، بسيط) وألوانه (6 ألوان) وحجمه ووضوحه، وتسحبه
لأي مكان في الشاشة. التغيير ينحفظ على طول، وإذا اللعبة شغالة يتغير العداد فيها خلال ثانية. ونفس الإعدادات موجودة في
المنيو داخل اللعبة. البرنامج ما يشتغل في الخلفية: تقدر تسكّره بعد ما تثبّت.

إذا ويندوز طلع لك "Windows protected your PC" اضغط **More info** وبعدها **Run anyway** (البرنامج مو موقّع).

### التثبيت

1. سكّر اللعبة.
2. شغّل **`ManualVI.exe`** واضغط "ثبّت المود". يدوّر على مجلد Larp أو VODKA بنفسه (أو اختره بزر تصفح).
3. أو بدون البرنامج: نزّل ملف `ManualVI-v….zip` وفكّه، وشغّل **`Install-Manual6.cmd`**، وللإزالة **`Uninstall-Manual6.cmd`**.

### الأزرار

| إكس بوكس | بلايستيشن | الوظيفة |
|---|---|---|
| B + X مع بعض | دائرة + مربع مع بعض | تشغيل وإطفاء القير العادي |
| B | دائرة | قير لفوق |
| X | مربع | قير لتحت |
| LB | L1 | الكلتش |
| RB + ← | R1 + ← | المنيو داخل اللعبة (أو Home في الكيبورد) |

يشتغل مع يد إكس بوكس، ومع يد DualSense و DualShock 4 (سلك أو بلوتوث).

### المميزات

- **عداد القير**: عداد فوق اللعبة وأنت سايق، فيه القير والسرعة (الحقيقية من فيزياء اللعبة) والـ rpm والبنزين ونوع الدفع، ويشتغل
  مع ملء الشاشة. شكله ولونه وحجمه ووضوحه ومكانه ووحدة السرعة تغيّرها من صفحة العداد في المنيو أو في البرنامج. يطلع وأنت راكب سيارة ويختفي لما تنزل أو توقف اللعبة (للحين
  ممكن يرمش أحياناً أو يتأخر في الاختفاء، وبنصلحه في تحديث جاي).
- **المنيو داخل اللعبة** (R1 + ← أو Home): نوع الدفع، وتشغيل القير العادي وإطفاؤه، وزر "إعدادات العداد" يفتح صفحة
  العداد، وزر "إعدادات المنيو" فيه لغة المنيو (عربي أو إنجليزي) ومكانه (يسار، بالنص، يمين) وحجمه (✕ أو Enter يدخل، ○ أو Esc يرجع). وهو مفتوح، أزراره ما توصل للعبة (ما يطلع الجوال).
- **التحكم بالجر (TC)** (من المنيو: خفيف، متوسط، قوي): إذا العجلات اللي تدفع زحلقت، يخفف ضغطة RT لين تمسك. لمبة
  TC في العداد تومض وهو يخفف. LT مع RT (برن اوت) يوقفه لين تفك LT. يشتغل بالكنترولر بس.
- **لانش كنترول** (من المنيو: 40٪ إلى 80٪ من أعلى لفة): وأنت واقف اضغط LT و RT كامل، يفك الكلتش ويثبّت اللفات
  (لمبة LAUNCH خضراء)، وفك LT تنطلق. وهو شغّال، LT و RT وأنت واقف لانش مو برن اوت.
- **التبديل السريع** (من المنيو، مع القير العادي): القير يدخل أول ما تضغط زر التبديل، بدون كلتش وبدون قطع بنزين،
  وتقدر تنزّل لأي قير على أي سرعة، حتى من الرابع للأول وأنت مسرع (المكينة توقف عند حدها والتواير اللي تدفع تنسحب
  لتحت). وهو طافي، التبديل على طريقة اللعبة، والتنزيل اللي يطلّع اللفات فوق الحد ينرفض.
- **الأشرطة السوداء** (من المنيو): تشيل الأشرطة السوداء اللي فوق وتحت الصورة، وترجعها.
- **قائمة تعديل الكراج (تجريبي)** (من المنيو): تفتح قائمة تعديل السيارة حقت اللعبة نفسها وأنت في أي مكان، بدون ما تروح
  الكراج. أول مرة لازم تدخل كراج تعديل بسيارتك وتطلع منه عشان المود يتعرف عليه، وبعدها الزر ينفتح. وأنت في مقعد
  السواق اضغط الزر وتطلع القائمة والكاميرا عند سيارتك خلال ثانيتين تقريباً، قريب من الكراج أو بعيد عنه. تضغط الزر مرة
  ثانية والقائمة مفتوحة يقفلها. وإذا الكراج ما يقبل السيارة الزر يكتب لك وما يعلّق. تشتغل على نسخة اللعبة 1.0.2.1 بس.
- **كل خيارات الكراجات**: اللعبة تعرض لسيارتك خيارات نوع الكراج اللي أنت فيه بس (شارع، سباق، عضلات، لورايدر،
  أوف رود وغيرها). مع المود أي كراج، ومعه القائمة اللي تفتحها من المنيو، يعرض لسيارتك خيارات كل الأنواع اللي
  تركب عليها. تشتغل على نسخة اللعبة 1.0.2.1 بس.
- **وزنية الدرفت لكل السيارات**: وزنية الدرفت (Drift Setup) في خانة Wheel Kit كانت تطلع لـ13 سيارة بس، وفي كراجات
  الشارع بس. الحين تطلع لكل سيارة عندها وزنية الشارع (Street Racing Setup) في هالخانة، وفي أي كراج. السيارات
  اللي ما فيها خانة Wheel Kit أصلاً، والدراجات، ما تتغير.
- **الأداء** (من المنيو): لوحة جنب العداد فيها وقت 0-100 كم/س (أو 0-60 ميل/س) من الوقوف مع أفضل وقت، وأعلى
  سرعة، وقوة G الحين وأعلى قيمة. تشغّلها وتطفيها وتصفّر أرقامها من صفحة الأداء في المنيو.
- **تبديل نوع الدفع** (من المنيو): دفع رباعي (AWD) أو خلفي (RWD) أو أمامي (FWD) للسيارة اللي أنت فيها. نوع الدفع
  يطلع في العداد تحت الـ rpm: رمادي إذا هو الأصلي، وأزرق إذا أنت غيّرته. يرجع للأصلي إذا اخترت الأصلي أو ركبت
  سيارة ثانية. وأنت مغيّره، ممكن السيارات اللي من نفس موديلك في الشارع تمشي بنفس الدفع.
- **بدون فرامل إجبارية**: إذا السيارة تنزلق لورا وأنت دايس بنزين، ما تفرمل لحالها ولا تولّع لمبات الفرامل.
- **العزم بعد لفة السيارة**: يظل عزم دوران المحرك متاحاً حتى بعد حدوث دوران غير منضبط للعجلات (انزلاق)؛ إذ ينزلق القابض (الكلاتش) بدلاً من أن تقطع اللعبة نقل الحركة، ولا ينخفض ​​دوران المحرك إلى مستوى الخمول (Idle)، بل يبقى عند المستوى الذي يحدده وضع دواسة الوقود إلى حين استعادة العجلات لتماسكها. وهكذا، فإن عزم الدوران الذي كانت اللعبة تهدره في السابق، يصل الآن إلى العجلات..
- **فك الكلتش والسيارة راجعة لورا**: إذا فكيت الكلتش أو الجلنط والسيارة لسا راجعة لورا وأنت دايس بنزين، الكلتش يعض مثل الحقيقي: المكينة تعطي التواير عزمها ومعه دفعة الكلتش، وبعدها كل سيارة على قوة مكينتها والقير اللي هي فيه، يا تفحط التواير يا يطيح العزم.
- **التبديل وقت التفحيط**: التبديل ما عاد يعلق وقت ما الكلتش ينزلق (كان ياخذ من ثانية إلى ثلاث ثواني).

### ملاحظات

- `MANUAL6=0` يطفي المود كامل، و `MANUAL6_OVERLAY=0` يطفي العداد.
- `MANUAL6_MENU_KEY` يغيّر زر المنيو بدل Home (رقم الزر، مثلاً `0x76` لزر F7).
- السجل في `Larp\logs\manual6.log` (في VODKA: مجلد `logs` اللي جنب `vodka.exe`).
- أول ما تشتغل اللعبة يشيّك المود على آخر إصدار في GitHub، وإذا فيه تحديث يطلع تنبيه فوق الشاشة (التحديث نفسه من
  `ManualVI.exe`). `MANUAL6_UPDATE_CHECK=0` يطفّي الفحص.
### الرخصة
[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/F1U82CAC7N)

كل الحقوق محفوظة © 2026 Lqpv (شوف ملف `LICENSE`). مسموح تنزّل الإصدارات الرسمية من هنا وتستخدمها مجاناً لنفسك.
ممنوع تعيد نشره أو ترفعه في مكان ثاني أو تبيعه أو تنشر نسخة معدّلة منه بدون إذن.

</div>

## English

A manual 6-speed gearbox mod for **larp** and **VODKA** (GTA VI, Xbox build **1.0.2.1**), loaded as a DLL from
the mods folder like the menus (`Larp\mods` for larp, the `mods` folder beside `vodka.exe` for VODKA), with
extra driving fixes and a gear display.

## The ManualVI app

Download just **`ManualVI.exe`** from the Releases page and run it. It shows all the mod's features and its controls,
installs or uninstalls the mod and opens its log. It downloads the mod from GitHub itself, checks it against the
SHA-256 GitHub gives, and installs it into the mods folder of larp or VODKA. Each time it opens it checks for a new version of the mod
or of the app itself, asks, and updates. Close the game before installing.

On its **Gauge** page you pick the gear gauge's style (dual, round, digital, sport, minimal), colours (6), size and
opacity, and drag it to any place on the screen. Saved at once; with the game running its gauge changes within a
second. The in-game menu has the same settings. The app does not run in the background: close it once installed.

If Windows shows "Windows protected your PC", press **More info**, then **Run anyway** (the app is not signed).

## Install

1. Close the game.
2. Run **`ManualVI.exe`** and press "Install the mod". It finds your Larp or VODKA folder (or pick it with Browse).
3. Or without the app: download `ManualVI-v….zip`, unzip it and run **`Install-Manual6.cmd`**;
   **`Uninstall-Manual6.cmd`** removes the mod.

## Controls

| Xbox | PlayStation | |
|---|---|---|
| B + X | Circle + Square | Manual on / off |
| B | Circle | Gear up |
| X | Square | Gear down |
| LB | L1 | Clutch |
| RB + ← | R1 + ← | The in-game menu (or Home on the keyboard) |

Works with XInput pads and with DualSense / DualShock 4 pads that larp reads itself (USB or Bluetooth).

- **Gear gauge**: drawn over the game (full screen too) while you drive: gear, speed (the real one, from the game's physics), rpm, throttle
  and drive layout. Style, colours, size, opacity, place and speed unit are set on the menu's gauge page or the app's. It shows in a car and hides on foot or while the game is paused (it may
  still flicker now and then or hide late; a later update will fix that). `MANUAL6_OVERLAY=0` turns it off.
- **In-game menu** (R1 + ← or Home): drive layout, manual gearbox on / off, "Gauge Settings", which opens the
  gauge's page, and "Menu Settings": the menu's language (Arabic or English), place (left, centre, right) and size (A / ✕ or Enter opens, B / ○ or Escape goes back). While it is open its buttons do not reach the game
  (no phone).
- **Traction control** (in the menu: low, medium, high): when the driven wheels spin, RT is eased back until they
  grip. The gauge's TC lamp flashes while it does. LT with RT (a burnout) stands it aside until LT is let go. Pad only.
- **Launch control** (in the menu: 40% to 80% of the top revs): standing, press LT and RT fully; the clutch goes in and
  the revs are held (a green LAUNCH lamp); let LT go to launch. While it is on, LT and RT standing launch instead of a
  burnout.
- **Quick shift** (in the menu, with the manual gearbox): the gear is in the moment the shift button is pressed, with no
  clutch work and no throttle cut, and any gear goes in at any speed, even first from fourth at full speed (the
  engine stops at its limiter and drags the driven wheels down). While it is off the game shifts its own way, and a
  downshift that would take the revs past the top is refused.
- **Black bars** (in the menu): removes the black bars above and below the picture, or brings them back.
- **Garage tuning menu (beta)** (in the menu): opens the game's own car tuning menu wherever you are, without
  driving to the garage. Drive into a tuning garage and out once first, so the mod learns it; the row then unlocks.
  In the driver's seat, press it: the menu opens with the camera at your car in about two seconds, near the garage
  or far from it. Pressing the row again while the menu is open closes it, and when the garage does not take the
  vehicle the row says so instead of hanging. Game build 1.0.2.1 only.
- **Every garage's options**: the game lists for your car only the options of the style of the garage you are in
  (street, race, muscle, lowrider, off-road and so on). With the mod any garage, and the menu opened from the
  in-game menu, lists the options of every style that fits your car. Game build 1.0.2.1 only.
- **Drift Setup on all cars**: the Drift Setup in the Wheel Kit slot used to be offered on 13 cars only, and only in
  street garages. It is now offered on every car that has the Street Racing Setup in that slot, in any garage.
  Cars with no Wheel Kit slot at all, and motorbikes, are unchanged.
- **Performance** (in the menu): a panel by the gauge with the time from a standstill to 100 km/h (or 60 mph) and
  the best, the top speed, and the G force now and its peak. Turned on / off and reset on the menu's Performance page.
- **Drive layout** (in the menu): all-wheel, rear-wheel or front-wheel drive for the car you drive, shown under the
  rpm (grey: the car's own, blue: switched). Back to the car's own with stock or when you drive another car.
  Cars of the same model nearby may drive the same way while it is switched. `MANUAL6_MENU_KEY` sets another menu
  key than Home (a virtual-key code, e.g. `0x76` for F7).
- `MANUAL6=0` turns the whole mod off. Log: `Larp\logs\manual6.log` (VODKA: the `logs` folder beside `vodka.exe`).
- When the game starts the mod asks GitHub for its latest release; if there is a newer one, a note at the top of
  the screen says so (the update itself is done with `ManualVI.exe`). `MANUAL6_UPDATE_CHECK=0` turns the check off.

## Driving changes

- No forced brake (and no brake lights) when the car slides backwards with the throttle held.
- Drive layout switch: the wheels' drive weights (`[wheel + 0x1188] + 4`), from which the drivetrain makes
  each wheel's share every frame.
- Engine torque kept after a spin: the clutch slips instead of the game cutting the drive, and the engine is
  not dragged to idle: it stays where the throttle holds it until the wheels catch up. The torque the game threw
  away now reaches the wheels.
- A clutch let out while the car still slides backwards (after a spin, the clutch or the handbrake let go, throttle held)
  bites as a real one does: the wheels get the engine's torque and what the engine gives up coming down, and from
  there each car spins its tyres or bogs by its own engine and gear.
- A gear change no longer hangs while the clutch slips (it used to take one to three seconds in a drift).

## How it works

- The game image is found with `LdrRegisterDllNotification` (larp maps it with `LoadLibraryExW`); the gearbox
  hooks go in before game code runs.
- Pad input: larp.exe's imports are redirected: `XInputGetState` for XInput pads, and `CreateFileW` /
  `ReadFile` / `GetOverlappedResultEx` for the Sony HID reports, edited before larp parses them.

## Build

```powershell
cargo build --release
copy target\release\manual6.dll package\
```

## License
[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/F1U82CAC7N)

All rights reserved, © 2026 Lqpv (see `LICENSE`). Free to download from here and use for yourself; no
redistributing, re-uploading, selling or publishing modified versions without permission.
