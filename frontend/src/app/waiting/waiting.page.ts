import { Component, input } from '@angular/core';
import { IonContent } from '@ionic/angular';

/** Page 2 (kiosk): loading screen while TouchDesigner renders the session's media. */
@Component({
  selector: 'app-waiting',
  templateUrl: 'waiting.page.html',
  styleUrls: ['waiting.page.scss'],
  imports: [IonContent],
})
export class WaitingPage {
  /** Session UUID from the route (`/waiting/:uuid`). */
  readonly uuid = input.required<string>();
}
