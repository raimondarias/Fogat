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
};

export function noticeText(notice: NoticeInfo, language: string): [title: string, text: string] {
  const texts = (TEXTS[language] ?? TEXTS.en!)[notice.kind];
  return [texts[0].replace('{server}', notice.server), texts[1]];
}
