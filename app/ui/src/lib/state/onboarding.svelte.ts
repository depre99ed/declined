// Le premier lancement se poursuit après la création du coffre (fichier de secours, puis questionnaire),
// alors que le cœur est déjà déverrouillé : ce drapeau garde l'écran affiché jusqu'à la fin.
class OnboardingState {
  active = $state(false);
  /** Questionnaire de confidentialité rouvert depuis les paramètres. */
  review = $state(false);
}
export const onboarding = new OnboardingState();
