export class OverlayRosterPolicy {
  private active = false;
  private scope = '';
  private dismissed = false;
  update(roster:{scope:string;phase:string;gameplayStarted?:boolean}):'players'|'build'|null {
    const active=['GameStart','InProgress','Reconnect'].includes(roster.phase);
    if(!active){this.active=false;this.dismissed=false;this.scope=roster.scope;return null;}
    const entered=!this.active||this.scope!==roster.scope;
    if(entered)this.dismissed=false;
    this.active=true;this.scope=roster.scope;
    if(roster.gameplayStarted&&!this.dismissed){this.dismissed=true;return 'build';}
    return entered?'players':null;
  }
}
