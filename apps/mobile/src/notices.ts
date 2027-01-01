import type { NoticeInfo } from './link';

type Texts = Record<NoticeInfo['kind'], [title: string, text: string]>;

/** Apart from the rest: they are also shown with the app closed. */
const TEXTS: Record<string, Texts> = {
  es: {
    crashed: ['{server} se ha cerrado solo', 'Ábrelo para volver a encenderlo.'],
    restarting: ['{server} se ha cerrado solo', 'Fogat lo está volviendo a encender.'],
    gaveUp: ['{server} no arranca', 'Hace falta revisarlo: mira su consola.'],
    lowMemory: ['Queda muy poca RAM en tu PC', 'Los servidores pueden ir lentos o cerrarse.'],
  },
  en: {
    crashed: ['{server} closed by itself', 'Open it to start it again.'],
    restarting: ['{server} closed by itself', 'Fogat is starting it again.'],
    gaveUp: ['{server} does not start', 'It needs a look: check its console.'],
    lowMemory: ['Your PC is very low on RAM', 'Servers may slow down or close.'],
  },
  pt: {
    crashed: ['{server} fechou sozinho', 'Abra para ligá-lo de novo.'],
    restarting: ['{server} fechou sozinho', 'O Fogat está ligando-o de novo.'],
    gaveUp: ['{server} não inicia', 'É preciso revisar: veja o console.'],
    lowMemory: ['Resta pouca RAM no seu PC', 'Os servidores podem ficar lentos ou fechar.'],
  },
  fr: {
    crashed: ['{server} s’est fermé tout seul', 'Ouvrez-le pour le redémarrer.'],
    restarting: ['{server} s’est fermé tout seul', 'Fogat le redémarre.'],
    gaveUp: ['{server} ne démarre pas', 'À vérifier : regardez sa console.'],
    lowMemory: ['Il reste très peu de RAM sur votre PC', 'Les serveurs peuvent ralentir ou se fermer.'],
  },
  de: {
    crashed: ['{server} hat sich beendet', 'Öffne ihn, um ihn wieder zu starten.'],
    restarting: ['{server} hat sich beendet', 'Fogat startet ihn gerade neu.'],
    gaveUp: ['{server} startet nicht', 'Sieh dir die Konsole an.'],
    lowMemory: ['Auf deinem PC ist kaum noch RAM frei', 'Server können langsam werden oder sich beenden.'],
  },
  it: {
    crashed: ['{server} si è chiuso da solo', 'Aprilo per riavviarlo.'],
    restarting: ['{server} si è chiuso da solo', 'Fogat lo sta riavviando.'],
    gaveUp: ['{server} non si avvia', 'Va controllato: guarda la console.'],
    lowMemory: ['Resta pochissima RAM sul PC', 'I server possono rallentare o chiudersi.'],
  },
  nl: {
    crashed: ['{server} is vanzelf gestopt', 'Open de server om hem weer te starten.'],
    restarting: ['{server} is vanzelf gestopt', 'Fogat start de server opnieuw.'],
    gaveUp: ['{server} start niet', 'Controleer de server: bekijk de console.'],
    lowMemory: ['Je pc heeft bijna geen RAM meer', 'Servers kunnen traag worden of stoppen.'],
  },
  sv: {
    crashed: ['{server} stängdes av sig själv', 'Öppna för att starta den igen.'],
    restarting: ['{server} stängdes av sig själv', 'Fogat startar den igen.'],
    gaveUp: ['{server} startar inte', 'Den behöver ses över: titta i konsolen.'],
    lowMemory: ['Datorn har nästan slut på RAM', 'Servrar kan bli långsamma eller stängas.'],
  },
  pl: {
    crashed: ['Serwer {server} sam się wyłączył', 'Otwórz go, aby uruchomić ponownie.'],
    restarting: ['Serwer {server} sam się wyłączył', 'Fogat uruchamia go ponownie.'],
    gaveUp: ['Serwer {server} się nie uruchamia', 'Wymaga sprawdzenia: zajrzyj do konsoli.'],
    lowMemory: ['Na komputerze kończy się pamięć RAM', 'Serwery mogą zwolnić lub się wyłączyć.'],
  },
  cs: {
    crashed: ['Server {server} se sám ukončil', 'Otevřete jej a znovu spusťte.'],
    restarting: ['Server {server} se sám ukončil', 'Fogat jej znovu spouští.'],
    gaveUp: ['Server {server} se nespustí', 'Je třeba jej zkontrolovat: podívejte se do konzole.'],
    lowMemory: ['V počítači dochází paměť RAM', 'Servery se mohou zpomalit nebo ukončit.'],
  },
  ro: {
    crashed: ['{server} s-a închis singur', 'Deschide-l ca să îl pornești din nou.'],
    restarting: ['{server} s-a închis singur', 'Fogat îl repornește.'],
    gaveUp: ['{server} nu pornește', 'Trebuie verificat: uită-te în consolă.'],
    lowMemory: ['PC-ul mai are foarte puțină memorie RAM', 'Serverele pot încetini sau se pot închide.'],
  },
  hu: {
    crashed: ['A(z) {server} magától leállt', 'Nyissa meg az újraindításhoz.'],
    restarting: ['A(z) {server} magától leállt', 'A Fogat újraindítja.'],
    gaveUp: ['A(z) {server} nem indul el', 'Ellenőrizni kell: nézze meg a konzolt.'],
    lowMemory: ['Kevés a szabad RAM a számítógépen', 'A szerverek lelassulhatnak vagy leállhatnak.'],
  },
  el: {
    crashed: ['Ο διακομιστής {server} έκλεισε μόνος του', 'Ανοίξτε τον για να τον ξεκινήσετε ξανά.'],
    restarting: ['Ο διακομιστής {server} έκλεισε μόνος του', 'Το Fogat τον ξεκινά ξανά.'],
    gaveUp: ['Ο διακομιστής {server} δεν ξεκινά', 'Χρειάζεται έλεγχο: δείτε την κονσόλα του.'],
    lowMemory: ['Ο υπολογιστής έχει ελάχιστη ελεύθερη RAM', 'Οι διακομιστές μπορεί να αργούν ή να κλείσουν.'],
  },
  ru: {
    crashed: ['Сервер {server} неожиданно остановился', 'Откройте его, чтобы запустить снова.'],
    restarting: ['Сервер {server} неожиданно остановился', 'Fogat запускает его снова.'],
    gaveUp: ['Сервер {server} не запускается', 'Требуется проверка: посмотрите консоль.'],
    lowMemory: ['На компьютере почти закончилась память', 'Серверы могут замедлиться или остановиться.'],
  },
  uk: {
    crashed: ['Сервер {server} несподівано зупинився', 'Відкрийте його, щоб запустити знову.'],
    restarting: ['Сервер {server} несподівано зупинився', 'Fogat запускає його знову.'],
    gaveUp: ['Сервер {server} не запускається', 'Потрібна перевірка: перегляньте консоль.'],
    lowMemory: ['На комп’ютері майже не лишилося пам’яті', 'Сервери можуть сповільнитися або зупинитися.'],
  },
  tr: {
    crashed: ['{server} kendiliğinden kapandı', 'Yeniden başlatmak için açın.'],
    restarting: ['{server} kendiliğinden kapandı', 'Fogat yeniden başlatıyor.'],
    gaveUp: ['{server} başlamıyor', 'İncelenmesi gerekiyor: konsoluna bakın.'],
    lowMemory: ['Bilgisayarınızda çok az RAM kaldı', 'Sunucular yavaşlayabilir veya kapanabilir.'],
  },
  ar: {
    crashed: ['توقف الخادم {server} من تلقاء نفسه', 'افتحه لتشغيله من جديد.'],
    restarting: ['توقف الخادم {server} من تلقاء نفسه', 'يعيد Fogat تشغيله الآن.'],
    gaveUp: ['الخادم {server} لا يعمل', 'يحتاج إلى مراجعة: اطّلع على وحدة التحكم.'],
    lowMemory: ['الذاكرة المتبقية في حاسوبك قليلة جدًا', 'قد تصبح الخوادم بطيئة أو تتوقف.'],
  },
  id: {
    crashed: ['{server} berhenti sendiri', 'Buka untuk menjalankannya lagi.'],
    restarting: ['{server} berhenti sendiri', 'Fogat sedang menjalankannya lagi.'],
    gaveUp: ['{server} tidak dapat dijalankan', 'Perlu diperiksa: lihat konsolnya.'],
    lowMemory: ['RAM di PC Anda hampir habis', 'Server dapat melambat atau berhenti.'],
  },
  vi: {
    crashed: ['{server} đã tự tắt', 'Mở để khởi động lại.'],
    restarting: ['{server} đã tự tắt', 'Fogat đang khởi động lại.'],
    gaveUp: ['{server} không khởi động được', 'Cần kiểm tra: hãy xem bảng điều khiển.'],
    lowMemory: ['PC của bạn còn rất ít RAM', 'Máy chủ có thể chậm hoặc bị tắt.'],
  },
  zh: {
    crashed: ['{server} 意外停止', '打开应用即可重新启动。'],
    restarting: ['{server} 意外停止', 'Fogat 正在重新启动它。'],
    gaveUp: ['{server} 无法启动', '需要检查：请查看控制台。'],
    lowMemory: ['电脑内存即将耗尽', '服务器可能会变慢或关闭。'],
  },
  'zh-TW': {
    crashed: ['{server} 意外停止', '開啟應用程式即可重新啟動。'],
    restarting: ['{server} 意外停止', 'Fogat 正在重新啟動它。'],
    gaveUp: ['{server} 無法啟動', '需要檢查：請查看控制台。'],
    lowMemory: ['電腦記憶體即將用盡', '伺服器可能會變慢或關閉。'],
  },
  ja: {
    crashed: ['{server} が予期せず停止しました', '開いて再起動してください。'],
    restarting: ['{server} が予期せず停止しました', 'Fogat が再起動しています。'],
    gaveUp: ['{server} が起動しません', '確認が必要です。コンソールをご覧ください。'],
    lowMemory: ['PC の空きメモリがほとんどありません', 'サーバーが遅くなったり停止したりすることがあります。'],
  },
  ko: {
    crashed: ['{server} 서버가 예기치 않게 종료되었습니다', '앱을 열어 다시 시작하세요.'],
    restarting: ['{server} 서버가 예기치 않게 종료되었습니다', 'Fogat이 다시 시작하고 있습니다.'],
    gaveUp: ['{server} 서버가 시작되지 않습니다', '확인이 필요합니다. 콘솔을 살펴보세요.'],
    lowMemory: ['PC의 RAM이 거의 남지 않았습니다', '서버가 느려지거나 종료될 수 있습니다.'],
  },
};

export const noticeTexts = (language: string): Texts => TEXTS[language] ?? TEXTS.en!;

export function noticeText(notice: NoticeInfo, language: string): [title: string, text: string] {
  const texts = noticeTexts(language)[notice.kind];
  return [texts[0].replace('{server}', notice.server), texts[1]];
}
