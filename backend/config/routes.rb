# frozen_string_literal: true

Rails.application.routes.draw do
  namespace :api do
    namespace :v1 do
      get "health", to: "health#show"

      resources :clinics, only: %i[index show], param: :slug do
        get :availability, to: "availability#index"
      end

      resources :appointments, only: %i[index create]
    end
  end
end
