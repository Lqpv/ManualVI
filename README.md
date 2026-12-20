# manualVI

[العربية](#العربية) | [English](#english)

<div dir="rtl">

## العربية

مود قير عادي (يدوي) بست سرعات لـ **كل لانشرات اللعبة** من عائلة larp (larp وكل اللي مبني عليه، مهما كان اسمه)
(GTA VI، نسخة إكس بوكس **1.0.2.1**). ينحط كملف DLL في مجلد `mods` حق اللانشر مثل المنيوهات. المود ما يعتمد
على اسم اللانشر: يتعرف عليه من طريقة شغله. ومعه تعديلات على القيادة وعداد للقير.

### برنامج ManualVI

نزّل **`ManualVI.exe`** بس من صفحة الإصدارات (Releases) وشغّله. البرنامج فيه كل مميزات المود وأزراره، ومنه تثبّت المود
أو تحذفه وتفتح السجل. ينزّل المود بنفسه من GitHub، ويتأكد إنه نفس اللي في GitHub (SHA-256)، ويثبّته في مجلد مودات اللانشر اللي عندك.
وكل ما تفتحه يتحقق إذا فيه نسخة جديدة من المود أو من البرنامج نفسه، وإذا فيه يسألك ويحدّث. سكّر اللعبة قبل التثبيت.

في صفحة **العداد** تختار شكل عداد القير (عدادين، دائري، رقمي، رياضي، بسيط) وألوانه (6 ألوان) وحجمه ووضوحه، وتسحبه
لأي مكان في الشاشة. التغيير ينحفظ على طول، وإذا اللعبة شغالة يتغير العداد فيها خلال ثانية. ونفس الإعدادات موجودة في
المنيو داخل اللعبة. البرنامج ما يشتغل في الخلفية: تقدر تسكّره بعد ما تثبّت.

في صفحة **ملصقاتي** تحط ملصقاتك على زجاج السيارة: واحد للزجاج الأمامي ولين 6 للخلفي. اضغط على خانة وحط صورة، أو
اكتب نص (عربي أو إنجليزي) وتختار خطه ولونه (وتقدر تضيف خطوطك)، أو اسحب صورة من ملفاتك على الخانة. في اللعبة تلقاها في
الكراج: Cosmetics ← Decals ← Front Window Custom أو Rear Window Custom، وتبان بعد ما تشغّل اللعبة من جديد.

في صفحة **تلبيساتي** تسوي تلبيسة (livery) كاملة لسيارتك على مجسمها 3D: اضغط "تلبيسة جديدة" واختر السيارة
(101 سيارة)، لفّها بالماوس، وبعدها أضف صورك ونصوصك وأشكال جاهزة (خطوط سباق، سهم، نجمة...)
عليها مثل الملصقات: اسحب العنصر للتحريك، وعجلة الماوس للتكبير، وتقدر تدوّره وتعكسه وتنسخه للجهة الثانية من
السيارة. فيه رجوع وتقديم (Ctrl+Z و Ctrl+Y)، والتصميم ينحفظ بعناصره: تفتح التلبيسة بعدين وتعدّل أي ملصق أو نص فيها.
مع خيار "اللون من صبغ اللعبة" (شغال في التصاميم الجديدة) التلبيسة تصير ملصقات وخطوط بس: الأماكن اللي ما رسمت فيها
يبان فيها صبغ سيارتك من اللعبة، وتغيّر اللون من الكراج والتصميم باقي فوقه. طفّه إذا تبي لون خلفية يغطي السيارة كلها.
اللي يبي يرسم التلبيسة في برنامج رسم يلقى تحت "خيارات متقدمة" زر "صدّر مع المخطط": يحفظ التصميم 2048×2048 وفوقه
مخطط السيارة (حدود قطع البدي بخطوط وردية وأسماء الجهات). ارسم عليه في برنامج يحفظ الشفافية وخله 2048×2048،
ورجّعه من "صورة كاملة": المخطط ينشال لحاله واللي يدخل اللعبة رسمك بس. وتحتها بعد اللوحة المفرودة والدليل وشبكة
التجربة. في اللعبة تلقاها في الكراج: Cosmetics ← Willie's Creations ← My Livery، وأي تغيير يبان بعد ما تشغّل
اللعبة من جديد.

إذا ويندوز طلع لك "Windows protected your PC" اضغط **More info** وبعدها **Run anyway** (البرنامج مو موقّع).

### التثبيت

1. سكّر اللعبة.
2. شغّل **`ManualVI.exe`** واضغط "ثبّت المود". يدوّر على مجلد اللانشر بنفسه، أي لانشر كان (أو اختره بزر تصفح: المجلد اللي فيه برنامج اللانشر أو فيه `bin` ومجلد `mods`).
3. أو بدون البرنامج: نزّل ملف `ManualVI-v….zip` وفكّه، وشغّل **`Install-Manual6.cmd`**، وللإزالة **`Uninstall-Manual6.cmd`**.

### الأزرار

| إكس بوكس | بلايستيشن | الوظيفة |
|---|---|---|
| B + X مع بعض | دائرة + مربع مع بعض | تشغيل وإطفاء القير العادي |
| B | دائرة | قير لفوق |
| X | مربع | قير لتحت |
| LB | L1 | الكلتش |
| RB + ← | R1 + ← | المنيو داخل اللعبة (أو Home في الكيبورد) |

يشتغل مع يد إكس بوكس، ومع يد DualSense و DualShock 4 (سلك أو بلوتوث)، ومع أي يد يقراها اللانشر عن طريق SDL.

### المميزات

- **عداد القير**: عداد فوق اللعبة وأنت سايق، فيه القير والسرعة (الحقيقية من فيزياء اللعبة) والـ rpm والبنزين ونوع الدفع، ويشتغل
  مع ملء الشاشة. شكله ولونه وحجمه ووضوحه ومكانه ووحدة السرعة تغيّرها من صفحة العداد في المنيو أو في البرنامج. يطلع وأنت راكب سيارة ويختفي لما تنزل أو توقف اللعبة (للحين
  ممكن يرمش أحياناً أو يتأخر في الاختفاء، وبنصلحه في تحديث جاي).
- **المنيو داخل اللعبة** (R1 + ← أو Home): كل خيار له أيقونة وتحت الخيارات سطر يشرح الخيار اللي أنت عليه. فيه نوع الدفع، وتشغيل
  القير العادي وإطفاؤه، وزر "العداد ولوحة الأداء" يفتح صفحة العداد ومعها إعدادات لوحة الأداء، وزر "إعدادات المنيو" فيه
  مكان المنيو (يسار، بالنص، يمين) وحجمه، واللغة (عربي أو إنجليزي) آخر خيار في الصفحة الرئيسية (✕ أو Enter يدخل، ○ أو Esc يرجع). وهو مفتوح، أزراره ما توصل للعبة (ما يطلع الجوال).
- **التحكم بالجر (TC)** (من المنيو: خفيف، متوسط، قوي): إذا العجلات اللي تدفع زحلقت، يخفف ضغطة RT لين تمسك. لمبة
  TC في العداد تومض وهو يخفف. LT مع RT (برن اوت) يوقفه لين تفك LT. يشتغل بالكنترولر بس.
- **لانش كنترول** (من المنيو: 40٪ إلى 80٪ من أعلى لفة): وأنت واقف اضغط LT و RT كامل، يفك الكلتش ويثبّت اللفات
  (لمبة LAUNCH خضراء)، وفك LT تنطلق. وهو شغّال، LT و RT وأنت واقف لانش مو برن اوت.
- **التبديل السريع** (من المنيو، مع القير العادي): القير يدخل أول ما تضغط زر التبديل، بدون كلتش وبدون قطع بنزين،
  وتقدر تنزّل لأي قير على أي سرعة، حتى من الرابع للأول وأنت مسرع (المكينة توقف عند حدها والتواير اللي تدفع تنسحب
  لتحت). وهو طافي، التبديل على طريقة اللعبة، والتنزيل اللي يطلّع اللفات فوق الحد ينرفض.
- **قائمة تعديل الكراج (تجريبي)** (من المنيو): تفتح قائمة تعديل السيارة حقت اللعبة نفسها وأنت في أي مكان، بدون ما تروح
  الكراج، ومن أول ما تشغّل اللعبة بدون ما تزور أي كراج قبل. وأنت في مقعد السواق اضغط الزر وتطلع قائمة كراج
  Vice Auto Customs والكاميرا عند سيارتك خلال ثواني، وين ما كنت وأي كراج دخلته قبل. تضغط الزر مرة
  ثانية والقائمة مفتوحة يقفلها. وإذا الكراج ما يقبل السيارة الزر يكتب لك وما يعلّق. تشتغل على نسخة اللعبة 1.0.2.1 بس.
- **كل خيارات الكراجات**: اللعبة تعرض لسيارتك خيارات نوع الكراج اللي أنت فيه بس (شارع، سباق، عضلات، لورايدر،
  أوف رود وغيرها). مع المود أي كراج، ومعه القائمة اللي تفتحها من المنيو، يعرض لسيارتك خيارات كل الأنواع اللي
  تركب عليها. تشتغل على نسخة اللعبة 1.0.2.1 بس.
- **تعديلات الكراج مجانية** (من المنيو، طافي من الأصل): كل تعديل في الكراج ينكتب عليه «مجاني» وتشتريه بدون ما ينخصم
  من فلوسك شي. يشتغل في الكراج الحقيقي وفي قائمة الكراج اللي تفتحها من المنيو.
- **أي سيارة تدخل الكراج** (من المنيو، شغّال من الأصل): الكراج يقبل السيارات اللي اللعبة ترفضها، مثل سيارات الشرطة
  والجيش، وتعدّلها مثل أي سيارة. اللي ينعرض لكل سيارة هو اللي اللعبة مجهّزته لها.
- **كل تعديلات الكراج: مفتوحة أو مقفلة** (من المنيو): خيار واحد يفتح كل خيارات الكراجات ووزنية الدرفت لكل السيارات
  (اللي تحت) أو يقفلها ويرجّع القوائم مثل اللعبة الأصلية. يمشي من فتحة الكراج الجاية، وخانة ارتفاع السيارة تبقى في
  الحالتين.
- **وزنية الدرفت لكل السيارات**: وزنية الدرفت (Drift Setup) في خانة Wheel Kit كانت تطلع لـ13 سيارة بس، وفي كراجات
  الشارع بس. الحين تطلع لكل سيارة عندها وزنية الشارع (Street Racing Setup) في هالخانة، وفي أي كراج. السيارات
  اللي ما فيها خانة Wheel Kit أصلاً، والدراجات، ما تتغير.
- **ارتفاع السيارة من قائمة الكراج**: في تبويب PRO BUILDS داخل الكراج تطلع خانة جديدة تحت Wheel Kits اسمها
  Suspensions. تدخلها مثل أي خانة ثانية وتلقى ثلاث اختيارات: الأمامي (Front) والخلفي (Rear) والاثنين مع بعض
  (Front & Rear)، وكل واحد مربع فيه الارتفاع بالسنتيمتر. يمين ويسار تنقلك بينها، وفوق وتحت (الأسهم أو أسهم
  اليد) ترفع وتنزل. الحد من 25 سم تحت إلى 25 سم فوق. الرفع والتنزيل معاينة بس: تشوفه على السيارة على طول
  والرقم يصير أصفر، وما يثبت إلا لما تضغط X في اليد (أو Enter أو زر الشراء في الكيبورد). لو طلعت بدون ما
  تضغط ترجع السيارة مثل ما كانت. الاختيار اللي ما له ارتفاع مثبّت مكتوب تحته Not owned، واللي مثبّت مكتوب تحته
  Applied. التثبيت مجاني وما يخصم فلوس، وما يغيّر كفرات السيارة ولا شكلها، والارتفاع ينزاد فوق أي ترتيب كفرات
  جاهز تركّبه، وينحفظ لكل موديل سيارة ويرجع لحاله كل ما ركبتها، حتى بعد ما تقفل اللعبة. تشتغل على نسخة اللعبة
  1.0.2.1 بس، وللسيارات اللي فيها خانة Wheel Kits.
- **مكان الكفرات من قائمة الكراج**: تحت Suspensions خانة ثانية اسمها Wheel Position، فيها اختيارين: الأمامي (Front)
  والخلفي (Rear). فوق تقدّم الكفرات (المحور كله) لقدام سنتيمتر كل ضغطة، وتحت ترجعها لورا، لين 50 سم لكل جهة. مفيدة
  لو بدّلت شكل السيارة بموديل ثاني وطلعت الكفرات مو في مكانها تحت الرفارف. مثل الارتفاع: معاينة لين تضغط X (أو
  Enter)، وتنحفظ لكل موديل سيارة وترجع لحالها كل ما ركبتها. الكفرات تنتقل في الشكل وفي الفيزياء مع بعض (المسافة بين
  المحورين تتغير فعلاً)، وكل سيارات نفس الموديل في الشارع تاخذ نفس المكان.
- **ميلان الكفرات (Camber) من قائمة الكراج**: خانة Camber تحت Wheel Position، فيها الأمامي (Front) والخلفي (Rear).
  تحت يميّل راس الكفرات لداخل (كامبر سالب) نص درجة كل ضغطة، وفوق يميّلها لبرا، لين 15 درجة لكل جهة. معاينة لين تضغط
  X (أو Enter)، ومجاني، وينحفظ لكل موديل سيارة وينزاد فوق كامبر أي ترتيب كفرات جاهز. يغيّر سيارتك بس، مو باقي
  سيارات نفس الموديل.
- **تباعد الكفرات (Wheel Spacing) من قائمة الكراج**: خانة Wheel Spacing تحتها، الأمامي والخلفي. فوق يطلّع الكفرات
  لبرا سنتيمتر كل ضغطة (مثل السبيسر)، وتحت يدخّلها، لين 30 سم لكل جهة. الكفرات تنتقل في الشكل وفي الفيزياء مع بعض
  (عرض السيارة على الأرض يتغير فعلاً)، وينحفظ لكل موديل سيارة.
- **تشغيل وإطفاء الارتفاع ومكان الكفرات** (من المنيو، قسم الكراج): خيار "ارتفاع السيارة" وخيار "مكان الكفرات". لو
  طفيت واحد تختفي خانته من الكراج والسيارات ترجع لارتفاعها أو مكان كفراتها الأصلي، واللي ثبّته ما ينمسح: يرجع لما
  تشغّله. الاثنين شغّالين من البداية. خيار "مكان الكفرات" يشغّل ويطفّي معه خانتي Camber و Wheel Spacing.
- **الأداء** (من المنيو): لوحة جنب العداد فيها وقت 0-100 كم/س (أو 0-60 ميل/س) من الوقوف مع أفضل وقت، وأعلى
  سرعة، وقوة G الحين وأعلى قيمة. تشغّلها وتطفيها وتصفّر أرقامها من صفحة العداد ولوحة الأداء في المنيو.
- **الحصان والعزم** (من صفحة العداد ولوحة الأداء في المنيو): خانة جنب العداد فيها حصان المكينة وعزمها (نيوتن متر) الحين وأعلى
  قيمة، محسوبة من عزم مكينة اللعبة ولفاتها. تشتغل لحالها أو مع لوحة الأداء.
- **تبديل نوع الدفع** (من المنيو): دفع رباعي (AWD) أو خلفي (RWD) أو أمامي (FWD) للسيارة اللي أنت فيها. نوع الدفع
  يطلع في العداد تحت الـ rpm: رمادي إذا هو الأصلي، وأزرق إذا أنت غيّرته. يرجع للأصلي إذا اخترت الأصلي أو ركبت
  سيارة ثانية. وأنت مغيّره، ممكن السيارات اللي من نفس موديلك في الشارع تمشي بنفس الدفع.
- **بدون فرامل إجبارية**: إذا السيارة تنزلق لورا وأنت دايس بنزين، ما تفرمل لحالها ولا تولّع لمبات الفرامل.
- **العزم بعد لفة السيارة**: يظل عزم دوران المحرك متاحاً حتى بعد حدوث دوران غير منضبط للعجلات (انزلاق)؛ إذ ينزلق القابض (الكلاتش) بدلاً من أن تقطع اللعبة نقل الحركة، ولا ينخفض ​​دوران المحرك إلى مستوى الخمول (Idle)، بل يبقى عند المستوى الذي يحدده وضع دواسة الوقود إلى حين استعادة العجلات لتماسكها. وهكذا، فإن عزم الدوران الذي كانت اللعبة تهدره في السابق، يصل الآن إلى العجلات..
- **فك الكلتش والسيارة راجعة لورا**: إذا فكيت الكلتش أو الجلنط والسيارة لسا راجعة لورا وأنت دايس بنزين، الكلتش يعض مثل الحقيقي: المكينة تعطي التواير عزمها ومعه دفعة الكلتش، وبعدها كل سيارة على قوة مكينتها والقير اللي هي فيه، يا تفحط التواير يا يطيح العزم.
- **مساعد التفحيط للخلف: شغّال أو طافي** (من المنيو): خيار واحد يطفّي كل اللي يخص تراجع السيارة عكس اتجاهها: بدون
  الفرامل الإجبارية، وبقاء عزم المكينة بعد اللفة، وعضّة الكلتش والسيارة راجعة لورا. وهو طافي ترجع طريقة اللعبة
  الأصلية: السيارة تفرمل لحالها لين توقف.
- **التبديل وقت التفحيط**: التبديل ما عاد يعلق وقت ما الكلتش ينزلق (كان ياخذ من ثانية إلى ثلاث ثواني).
- **ملصقات الزجاج حقتك** (من البرنامج): خانتين جدد في الكراج تحت Decals، الزجاج الأمامي والخلفي، فيها صورك ونصوصك
  اللي حطيتها في صفحة "ملصقاتي". تركّبها مثل أي ملصق في الكراج.
- **تلبيستك الخاصة** (من البرنامج): خيار "Mystery Paint Job" في الكراج تحت Willie's Creations يصير "My Livery"
  للسيارة اللي سويت لها تلبيسة في صفحة "تلبيساتي"، وينرسم بتصميمك على السيارة: فوق صبغ اللعبة إذا خيار "اللون
  من صبغ اللعبة" شغال، أو على السيارة كلها إذا طافي. تشتريه وتركّبه مثل أي تلبيسة ويبقى على السيارة. السيارات اللي
  ما سويت لها تلبيسة تبقى مثل ما هي، إلا إن كل تلبيسة على صبغ اللعبة تستعير صورة "Mystery Paint Job" حقت سيارة
  وحدة ما لها تلبيسة عندك (من آخر القائمة)، فخيار ذيك السيارة ممكن يطلع غلط.
- **الكراج بالعربي** (من المنيو، صفحة إعدادات المنيو): خانات ManualVI في الكراج (ارتفاع السيارة، مكان الكفرات،
  ملصقاتي) وأسماء ملصقاتك بالعربي. يحتاج مود التعريب، ويمشي من فتحة الكراج الجاية.

### ملاحظات

- `MANUAL6=0` يطفي المود كامل، و `MANUAL6_OVERLAY=0` يطفي العداد.
- `MANUAL6_MENU_KEY` يغيّر زر المنيو بدل Home (رقم الزر، مثلاً `0x76` لزر F7).
- السجل في `logs\manual6.log` جنب مجلد `mods` اللي فيه المود.
- أول ما تشتغل اللعبة يشيّك المود على آخر إصدار في GitHub، وإذا فيه تحديث يطلع تنبيه فوق الشاشة (التحديث نفسه من
  `ManualVI.exe`). `MANUAL6_UPDATE_CHECK=0` يطفّي الفحص.
### الرخصة
[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/F1U82CAC7N)

كل الحقوق محفوظة © 2026 Lqpv (شوف ملف `LICENSE`). مسموح تنزّل الإصدارات الرسمية من هنا وتستخدمها مجاناً لنفسك.
ممنوع تعيد نشره أو ترفعه في مكان ثاني أو تبيعه أو تنشر نسخة معدّلة منه بدون إذن.

خط البرنامج هو IBM Plex Sans Arabic (حقوقه لشركة IBM)، وهو برخصة SIL Open Font License 1.1: شوف
`app/fonts/OFL.txt`.

</div>

## English

A manual 6-speed gearbox mod for **every runner of the game** of larp's family (larp and all its forks, whatever
they are called) (GTA VI, Xbox build **1.0.2.1**), loaded as a DLL from the runner's `mods` folder like the menus.
The mod does not go by the runner's name: it tells a runner by how it works. With extra driving fixes and a gear
display.

## The ManualVI app

Download just **`ManualVI.exe`** from the Releases page and run it. It shows all the mod's features and its controls,
installs or uninstalls the mod and opens its log. It downloads the mod from GitHub itself, checks it against the
SHA-256 GitHub gives, and installs it into the mods folder of your runner. Each time it opens it checks for a new version of the mod
or of the app itself, asks, and updates. Close the game before installing.

On its **Gauge** page you pick the gear gauge's style (dual, round, digital, sport, minimal), colours (6), size and
opacity, and drag it to any place on the screen. Saved at once; with the game running its gauge changes within a
second. The in-game menu has the same settings. The app does not run in the background: close it once installed.

On its **My stickers** page you put your own stickers on the car's windows: one for the windscreen and up to 6 for the
rear window. Click a slot and pick a picture, or type a text (any language) and pick its font and colour (you can add
your own fonts), or drag a picture from your files onto a slot. In the game they are in the garage: Cosmetics >
Decals > Front Window Custom or Rear Window Custom, and show after you start the game again.

On its **Liveries** page you make a whole livery for your car on its 3D body: press "New livery" and pick the car
(101 cars), turn it with the mouse, then add your pictures, texts and ready shapes (racing
stripes, an arrow, a star...) to it like stickers: drag an item to move it, the wheel to size it, and you can turn it,
mirror it and copy it to the car's other side. There is undo and redo (Ctrl+Z, Ctrl+Y), and the design is kept with
its items: open the livery later and change any sticker or text in it. With "Paint from the game" ticked (it is, in
new designs) the livery is stickers and lines only: where you drew nothing, your car's paint from the game shows, and
you change the colour in the garage with the design staying on top. Untick it for a background colour over the whole
car. Those who draw a livery in a paint program find "Export with plan" under "Advanced": it writes the design at
2048×2048 with the car's plan on it (the edges of the body's pieces as pink lines, and the sides' names). Draw on it
in a program that keeps clear pixels, keep it 2048×2048, and bring it back with "Whole picture": the plan comes off
by itself and only your drawing goes into the game. The flat sheet, the guide and the test grid are there too. In the
game it is in the garage: Cosmetics > Willie's Creations > My Livery, and a change shows after you start the game
again.

If Windows shows "Windows protected your PC", press **More info**, then **Run anyway** (the app is not signed).

## Install

1. Close the game.
2. Run **`ManualVI.exe`** and press "Install the mod". It finds your runner's folder, whichever runner it is (or pick it with Browse: the folder with the runner's program, or with `bin` and a `mods` folder).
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

Works with XInput pads, with DualSense / DualShock 4 pads the runner reads itself (USB or Bluetooth), and with any pad the runner reads through SDL.

- **Gear gauge**: drawn over the game (full screen too) while you drive: gear, speed (the real one, from the game's physics), rpm, throttle
  and drive layout. Style, colours, size, opacity, place and speed unit are set on the menu's gauge page or the app's. It shows in a car and hides on foot or while the game is paused (it may
  still flicker now and then or hide late; a later update will fix that). `MANUAL6_OVERLAY=0` turns it off.
- **In-game menu** (R1 + ← or Home): every row has an icon, and a line under the rows says what the selected one
  does. Drive layout, manual gearbox on / off, "Gauge and performance", which opens the gauge's page with the
  performance panel's settings, "Menu settings": the menu's place (left, centre, right) and size, and the language
  (Arabic or English) as the last row of the main page (A / ✕ or Enter opens, B / ○ or Escape goes back). While it is open its buttons do not reach the game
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
- **Garage tuning menu (beta)** (in the menu): opens the game's own car tuning menu wherever you are, without
  driving to the garage, and from the start of the game with no garage visited first. In the driver's seat,
  press it: the menu of Vice Auto Customs opens with the camera at your car in a few seconds, wherever you are
  and whichever garage you were in before. Pressing the row again while the menu is open closes it, and when
  the garage does not take the vehicle the row says so instead of hanging. Game build 1.0.2.1 only.
- **Every garage's options**: the game lists for your car only the options of the style of the garage you are in
  (street, race, muscle, lowrider, off-road and so on). With the mod any garage, and the menu opened from the
  in-game menu, lists the options of every style that fits your car. Game build 1.0.2.1 only.
- **Free garage** (in the menu, off by default): every garage item reads "FREE" and is bought with nothing taken
  from your money. Works in a real garage and in the garage menu opened from the mod's menu.
- **Any vehicle in garages** (in the menu, on by default): garages take the vehicles the game turns away, such as
  police and army ones, and tune them like any car. What each vehicle is offered is what the game has for it.
- **All garage options: unlocked or locked** (in the menu): one switch opens every garage's options and the Drift
  Setup on all cars (below), or locks them, and the lists are as the game has them. From the next time a garage
  opens; the ride height's row stays either way.
- **Drift Setup on all cars**: the Drift Setup in the Wheel Kit slot used to be offered on 13 cars only, and only in
  street garages. It is now offered on every car that has the Street Racing Setup in that slot, in any garage.
  Cars with no Wheel Kit slot at all, and motorbikes, are unchanged.
- **Ride height from the garage's own list**: the garage's PRO BUILDS tab has a new row under Wheel Kits,
  Suspensions. Open it like any other row and there are three choices: Front, Rear, and Front & Rear, each a
  square with the height in centimetres. Left and right move between them, up and down (arrow keys or the D-pad)
  raise and lower. The range is from 25 cm down to 25 cm up. Raising and lowering is a preview: the car moves at
  once and the number turns amber, and it is only set when you press X on the pad (or Enter, or the keyboard's
  buy key). Leave without pressing it and the car goes back as it was. A choice with no height set reads
  Not owned, a set one reads Applied. Setting is free and takes no money, and changes neither the wheels nor the
  look of the car; the height adds to whatever wheel kit is fitted, is kept per car model and is set again
  whenever you drive it, also after the game is closed. Game version 1.0.2.1 only, on cars that have a Wheel Kits
  slot.
- **Wheel position from the garage's own list**: under Suspensions there is a second row, Wheel Position, with two
  choices: Front and Rear. Up moves that axle (both its wheels) forward a centimetre a press, down moves it back, up
  to 50 cm either way. Made for a car whose body was swapped for another model and whose wheels no longer sit
  under the arches. As with the height: a preview until you press X (or Enter), kept per car model and set again
  whenever you drive it. The wheels move in the look and in the physics alike (the distance between the axles
  really changes), and every car of the same model on the road gets the same position.
- **Camber from the garage's own list**: a Camber row under Wheel Position, with Front and Rear. Down leans the
  tops of those wheels in (negative camber) half a degree a press, up leans them out, up to 15 degrees either way.
  A preview until you press X (or Enter), free, kept per car model, and added to the camber of whatever wheel kit
  is fitted. It changes your car only, not the other cars of the model.
- **Wheel spacing from the garage's own list**: a Wheel Spacing row under it, Front and Rear. Up moves those wheels
  out a centimetre a press (as spacers do), down moves them in, up to 30 cm either way. The wheels move in the look
  and in the physics alike (the car's track really changes), and it is kept per car model.
- **Ride height and wheel position on / off** (in the menu, Garage section): the "Ride height" and "Wheel position"
  switches. Turn one off and its row is gone from the garage and cars are back at their own height or wheel
  position; what you set is not lost and comes back when you turn it on. Both are on to begin with. The "Wheel
  position" switch turns the Camber and Wheel Spacing rows on and off with it.
- **Performance** (in the menu): a panel by the gauge with the time from a standstill to 100 km/h (or 60 mph) and
  the best, the top speed, and the G force now and its peak. Turned on / off and reset on the menu's "Gauge and performance" page.
- **Power and torque** (on the menu's "Gauge and performance" page): a row by the gauge with the engine's horsepower and torque
  (Nm) now and their peaks, worked out from the game engine's torque and revs. On its own or with the panel.
- **Drive layout** (in the menu): all-wheel, rear-wheel or front-wheel drive for the car you drive, shown under the
  rpm (grey: the car's own, blue: switched). Back to the car's own with stock or when you drive another car.
  Cars of the same model nearby may drive the same way while it is switched. `MANUAL6_MENU_KEY` sets another menu
  key than Home (a virtual-key code, e.g. `0x76` for F7).
- `MANUAL6=0` turns the whole mod off. Log: `logs\manual6.log` beside the `mods` folder the mod is in.
- When the game starts the mod asks GitHub for its latest release; if there is a newer one, a note at the top of
  the screen says so (the update itself is done with `ManualVI.exe`). `MANUAL6_UPDATE_CHECK=0` turns the check off.
- **Your own window stickers** (from the app): two new garage rows under Decals, windscreen and rear window, with
  the pictures and texts you put on the app's "My stickers" page. Fitted like any garage sticker.
- **Your own livery** (from the app): the "Mystery Paint Job" item of the garage's Willie's Creations row becomes
  "My Livery" for a car you made a livery for on the app's "Liveries" page, and is drawn with your design on the car:
  over the game's paint when "Paint from the game" is ticked, over the whole car when it is not. Bought and fitted
  like any livery, and it stays on the car. Cars without a livery of yours are as they were, except that each livery
  over the game's paint borrows the "Mystery Paint Job" picture of one car you have no livery for (from the end of
  the list), so that car's item may look wrong.
- **Garage in Arabic** (in the menu, on the menu settings page): ManualVI's garage rows (ride height, wheel
  position, stickers) and your stickers' names in Arabic. Needs an Arabic translation mod; from the next time a
  garage opens.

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
- "Reverse slide assist" in the menu turns the three above off together (no forced brake, torque kept after a
  spin, the clutch biting while the car slides backwards): off, the game drives its own way and brakes the car to a
  stop first.
- A gear change no longer hangs while the clutch slips (it used to take one to three seconds in a drift).

## How it works

- The game image is found with `LdrRegisterDllNotification` (the runner maps it with `LoadLibraryExW`); the gearbox
  hooks go in before game code runs.
- Pad input: the runner's imports are redirected, whatever the runner is: `XInputGetState` for XInput pads,
  `CreateFileW` / `ReadFile` / `GetOverlappedResultEx` for the Sony HID reports (edited before the runner parses
  them), and `GetProcAddress` so that a runner reading pads through SDL3 gets the mod's `SDL_GetGamepadButton` /
  `SDL_GetGamepadAxis` (`src/sdl.rs`). `MANUAL6_SDL=0` leaves SDL alone.
- A runner is told by what its program holds (the mods switch `<NAME>_NO_MODS`), never by its name
  (`app/Runners.cs`, `scripts/install.ps1`).

## Build

```powershell
cargo build --release
copy target\release\manual6.dll package\
```

## License
[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/F1U82CAC7N)

All rights reserved, © 2026 Lqpv (see `LICENSE`). Free to download from here and use for yourself; no
redistributing, re-uploading, selling or publishing modified versions without permission.

The app's typeface is IBM Plex Sans Arabic (© IBM Corp.), under the SIL Open Font License 1.1: see
`app/fonts/OFL.txt`.
